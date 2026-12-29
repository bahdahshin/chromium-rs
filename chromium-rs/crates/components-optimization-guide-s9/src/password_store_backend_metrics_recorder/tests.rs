// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `password_store_backend_metrics_recorder_unittest.cc`. Each
//! `TEST_P` runs once for `kAccount` and once for `kNone`, the two values of
//! the instantiation.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{TestClock, TimeDelta};

use super::*;
use crate::android_backend_error::{AndroidBackendError, AndroidBackendErrorType};

const LATENCY_DELTA_MS: i64 = 123;
const SOME_BACKEND: &str = "SomeBackend";
const SOME_METHOD: &str = "MethodName";

const SPECIFIC_METRIC: &str = "PasswordManager.PasswordStoreSomeBackend.MethodName";
const DURATION_METRIC: &str = "PasswordManager.PasswordStoreSomeBackend.MethodName.Latency";
const SUCCESS_METRIC: &str = "PasswordManager.PasswordStoreSomeBackend.MethodName.Success";
const ERROR_CODE_METRIC: &str = "PasswordManager.PasswordStoreSomeBackend.MethodName.ErrorCode";
const API_ERROR_METRIC: &str = "PasswordManager.PasswordStoreSomeBackend.MethodName.APIError";
const CONNECTION_RESULT_METRIC: &str =
    "PasswordManager.PasswordStoreSomeBackend.MethodName.ConnectionResultCode";

// Metrics including the store infix.
const SPECIFIC_METRIC_WITH_STORE_INFIX: &str =
    "PasswordManager.PasswordStoreSomeBackend.Account.MethodName";
const DURATION_METRIC_WITH_STORE_INFIX: &str =
    "PasswordManager.PasswordStoreSomeBackend.Account.MethodName.Latency";
const SUCCESS_METRIC_WITH_STORE_INFIX: &str =
    "PasswordManager.PasswordStoreSomeBackend.Account.MethodName.Success";
const OVERALL_SUCCESS_METRIC_WITH_STORE_INFIX: &str =
    "PasswordManager.PasswordStoreSomeBackend.Account.Success";
const ERROR_CODE_METRIC_WITH_STORE_INFIX: &str =
    "PasswordManager.PasswordStoreSomeBackend.Account.MethodName.ErrorCode";
const OVERALL_ERROR_CODE_METRIC_WITH_STORE_INFIX: &str =
    "PasswordManager.PasswordStoreSomeBackend.Account.ErrorCode";
const API_ERROR_METRIC_WITH_STORE_INFIX: &str =
    "PasswordManager.PasswordStoreSomeBackend.Account.MethodName.APIError";
const OVERALL_API_ERROR_METRIC_WITH_STORE_INFIX: &str =
    "PasswordManager.PasswordStoreSomeBackend.Account.APIError";
const CONNECTION_RESULT_METRIC_WITH_STORE_INFIX: &str =
    "PasswordManager.PasswordStoreSomeBackend.Account.MethodName.ConnectionResultCode";

// Overall metrics.
const OVERALL_METRIC: &str = "PasswordManager.PasswordStoreBackend.MethodName";
const DURATION_OVERALL_METRIC: &str = "PasswordManager.PasswordStoreBackend.MethodName.Latency";
const SUCCESS_OVERALL_METRIC: &str = "PasswordManager.PasswordStoreBackend.MethodName.Success";
const ERROR_CODE_OVERALL_METRIC: &str = "PasswordManager.PasswordStoreAndroidBackend.ErrorCode";
const API_ERROR_OVERALL_METRIC: &str = "PasswordManager.PasswordStoreAndroidBackend.APIError";
const CONNECTION_RESULT_OVERALL_METRIC: &str =
    "PasswordManager.PasswordStoreAndroidBackend.ConnectionResultCode";

/// The `(value, count)` buckets of a histogram, sorted by value, as
/// `GetAllSamples` gives them.
fn buckets(histograms: &Histograms, name: &str) -> Vec<(i64, usize)> {
    let mut counts: BTreeMap<i64, usize> = BTreeMap::new();
    for sample in histograms.samples(name) {
        *counts.entry(sample).or_insert(0) += 1;
    }
    counts.into_iter().collect()
}

struct Fixture {
    histograms: Histograms,
    clock: TestClock,
    recorder: PasswordStoreBackendMetricsRecorder,
}

fn setup(store_type: PasswordStoreAndroidBackendType) -> Fixture {
    let histograms = Histograms::default();
    let clock = TestClock::default();
    let recorder = PasswordStoreBackendMetricsRecorder::new(
        histograms.clone(),
        Rc::new(clock.clone()),
        BackendInfix(SOME_BACKEND.to_owned()),
        MethodName(SOME_METHOD.to_owned()),
        store_type,
    );
    Fixture {
        histograms,
        clock,
        recorder,
    }
}

/// `AdvanceClock` in the test fixture.
fn advance_clock(fixture: &Fixture) {
    fixture
        .clock
        .advance(TimeDelta::from_millis(LATENCY_DELTA_MS));
}

fn has_store_type(store_type: PasswordStoreAndroidBackendType) -> bool {
    store_type != PasswordStoreAndroidBackendType::None
}

fn external_error(api: Option<i32>, connection: Option<i32>) -> AndroidBackendError {
    AndroidBackendError {
        r#type: AndroidBackendErrorType::ExternalError,
        api_error_code: api,
        connection_result_code: connection,
    }
}

fn record_metrics_success(store_type: PasswordStoreAndroidBackendType) {
    let fixture = setup(store_type);
    let h = &fixture.histograms;
    let has = has_store_type(store_type);

    // Checking started requests in the overall and backend-specific histogram.
    assert_eq!(buckets(h, SPECIFIC_METRIC), vec![(0, 1)]);
    assert_eq!(buckets(h, OVERALL_METRIC), vec![(0, 1)]);
    // Checking started the store-type-specific histogram.
    if has {
        assert_eq!(buckets(h, SPECIFIC_METRIC_WITH_STORE_INFIX), vec![(0, 1)]);
    } else {
        assert!(buckets(h, SPECIFIC_METRIC_WITH_STORE_INFIX).is_empty());
    }

    advance_clock(&fixture);
    fixture
        .recorder
        .record_metrics(SuccessStatus::Success, None);

    // Checking records in the backend-specific histogram.
    assert_eq!(h.total(DURATION_METRIC), 1);
    assert_eq!(buckets(h, DURATION_METRIC), vec![(LATENCY_DELTA_MS, 1)]);
    assert_eq!(buckets(h, SUCCESS_METRIC), vec![(1, 1)]);
    // Checking records in the overall histogram.
    assert_eq!(h.total(DURATION_OVERALL_METRIC), 1);
    assert_eq!(
        buckets(h, DURATION_OVERALL_METRIC),
        vec![(LATENCY_DELTA_MS, 1)]
    );
    assert_eq!(buckets(h, SUCCESS_OVERALL_METRIC), vec![(1, 1)]);
    // Checking completed requests in the overall and backend-specific histogram.
    assert_eq!(buckets(h, SPECIFIC_METRIC), vec![(0, 1), (2, 1)]);
    assert_eq!(buckets(h, OVERALL_METRIC), vec![(0, 1), (2, 1)]);

    // Checking the store-type-specific histograms.
    if has {
        assert_eq!(h.total(DURATION_METRIC_WITH_STORE_INFIX), 1);
        assert_eq!(
            buckets(h, DURATION_METRIC_WITH_STORE_INFIX),
            vec![(LATENCY_DELTA_MS, 1)]
        );
        assert_eq!(buckets(h, SUCCESS_METRIC_WITH_STORE_INFIX), vec![(1, 1)]);
        assert_eq!(
            buckets(h, OVERALL_SUCCESS_METRIC_WITH_STORE_INFIX),
            vec![(1, 1)]
        );
        assert_eq!(
            buckets(h, SPECIFIC_METRIC_WITH_STORE_INFIX),
            vec![(0, 1), (2, 1)]
        );
    } else {
        assert_eq!(h.total(DURATION_METRIC_WITH_STORE_INFIX), 0);
        assert!(buckets(h, SUCCESS_METRIC_WITH_STORE_INFIX).is_empty());
        assert_eq!(h.count(OVERALL_SUCCESS_METRIC_WITH_STORE_INFIX, 1), 0);
        assert!(buckets(h, SPECIFIC_METRIC_WITH_STORE_INFIX).is_empty());
    }
}

#[test]
fn record_metrics_success_account() {
    record_metrics_success(PasswordStoreAndroidBackendType::Account);
}

#[test]
fn record_metrics_success_none() {
    record_metrics_success(PasswordStoreAndroidBackendType::None);
}

fn record_metrics_external_error(
    store_type: PasswordStoreAndroidBackendType,
    connection_result_code: Option<i32>,
) {
    let fixture = setup(store_type);
    let h = &fixture.histograms;
    let has = has_store_type(store_type);

    advance_clock(&fixture);
    let error = external_error(Some(11010), connection_result_code);
    fixture.recorder.record_metrics(
        SuccessStatus::Error,
        Some(ErrorFromPasswordStoreOrAndroidBackend::AndroidBackend(
            error,
        )),
    );

    // Checking records in the backend-specific histogram.
    assert_eq!(h.total(DURATION_METRIC), 1);
    assert_eq!(buckets(h, DURATION_METRIC), vec![(LATENCY_DELTA_MS, 1)]);
    assert_eq!(buckets(h, SUCCESS_METRIC), vec![(0, 1)]);
    // External error.
    assert_eq!(buckets(h, ERROR_CODE_METRIC), vec![(7, 1)]);
    // No access.
    assert_eq!(buckets(h, API_ERROR_METRIC), vec![(11010, 1)]);
    match connection_result_code {
        Some(code) => assert_eq!(
            buckets(h, CONNECTION_RESULT_METRIC),
            vec![(i64::from(code), 1)]
        ),
        None => assert!(buckets(h, CONNECTION_RESULT_METRIC).is_empty()),
    }

    // Checking records in the store-type-specific histograms.
    if has {
        assert_eq!(h.total(DURATION_METRIC_WITH_STORE_INFIX), 1);
        assert_eq!(
            buckets(h, DURATION_METRIC_WITH_STORE_INFIX),
            vec![(LATENCY_DELTA_MS, 1)]
        );
        assert_eq!(buckets(h, SUCCESS_METRIC_WITH_STORE_INFIX), vec![(0, 1)]);
        assert_eq!(buckets(h, ERROR_CODE_METRIC_WITH_STORE_INFIX), vec![(7, 1)]);
        assert_eq!(
            buckets(h, OVERALL_ERROR_CODE_METRIC_WITH_STORE_INFIX),
            vec![(7, 1)]
        );
        assert_eq!(
            buckets(h, API_ERROR_METRIC_WITH_STORE_INFIX),
            vec![(11010, 1)]
        );
        assert_eq!(
            buckets(h, OVERALL_API_ERROR_METRIC_WITH_STORE_INFIX),
            vec![(11010, 1)]
        );
        match connection_result_code {
            Some(code) => assert_eq!(
                buckets(h, CONNECTION_RESULT_METRIC_WITH_STORE_INFIX),
                vec![(i64::from(code), 1)]
            ),
            None => assert!(buckets(h, CONNECTION_RESULT_METRIC_WITH_STORE_INFIX).is_empty()),
        }
    } else {
        assert_eq!(h.total(DURATION_METRIC_WITH_STORE_INFIX), 0);
        assert!(buckets(h, SUCCESS_METRIC_WITH_STORE_INFIX).is_empty());
        assert!(buckets(h, ERROR_CODE_METRIC_WITH_STORE_INFIX).is_empty());
        assert!(buckets(h, OVERALL_ERROR_CODE_METRIC_WITH_STORE_INFIX).is_empty());
        assert!(buckets(h, API_ERROR_METRIC_WITH_STORE_INFIX).is_empty());
        assert!(buckets(h, OVERALL_API_ERROR_METRIC_WITH_STORE_INFIX).is_empty());
        assert!(buckets(h, CONNECTION_RESULT_METRIC_WITH_STORE_INFIX).is_empty());
    }

    // Checking records in the overall histogram.
    assert_eq!(h.total(DURATION_OVERALL_METRIC), 1);
    assert_eq!(
        buckets(h, DURATION_OVERALL_METRIC),
        vec![(LATENCY_DELTA_MS, 1)]
    );
    assert_eq!(buckets(h, SUCCESS_OVERALL_METRIC), vec![(0, 1)]);
    assert_eq!(buckets(h, ERROR_CODE_OVERALL_METRIC), vec![(7, 1)]);
    assert_eq!(buckets(h, API_ERROR_OVERALL_METRIC), vec![(11010, 1)]);
    match connection_result_code {
        Some(code) => assert_eq!(
            buckets(h, CONNECTION_RESULT_OVERALL_METRIC),
            vec![(i64::from(code), 1)]
        ),
        None => assert!(buckets(h, CONNECTION_RESULT_OVERALL_METRIC).is_empty()),
    }

    // Checking completed requests in the overall and backend-specific histogram.
    assert_eq!(buckets(h, SPECIFIC_METRIC), vec![(0, 1), (2, 1)]);
    assert_eq!(buckets(h, OVERALL_METRIC), vec![(0, 1), (2, 1)]);
    // Checking completed requests in the store-type-specific histograms.
    if has {
        assert_eq!(
            buckets(h, SPECIFIC_METRIC_WITH_STORE_INFIX),
            vec![(0, 1), (2, 1)]
        );
    } else {
        assert!(buckets(h, SPECIFIC_METRIC_WITH_STORE_INFIX).is_empty());
    }
}

#[test]
fn record_metrics_external_error_account() {
    record_metrics_external_error(PasswordStoreAndroidBackendType::Account, None);
}

#[test]
fn record_metrics_external_error_none() {
    record_metrics_external_error(PasswordStoreAndroidBackendType::None, None);
}

#[test]
fn record_metrics_external_error_with_connection_result_account() {
    record_metrics_external_error(PasswordStoreAndroidBackendType::Account, Some(16));
}

#[test]
fn record_metrics_external_error_with_connection_result_none() {
    record_metrics_external_error(PasswordStoreAndroidBackendType::None, Some(16));
}

/// Shared body of the cancelled tests. `status` is the success status and
/// `request_status` the value of the request status histogram.
fn record_metrics_cancelled(
    store_type: PasswordStoreAndroidBackendType,
    status: SuccessStatus,
    request_status: i64,
) {
    let fixture = setup(store_type);
    let h = &fixture.histograms;
    let has = has_store_type(store_type);

    advance_clock(&fixture);
    fixture.recorder.record_metrics(status, None);

    // Checking records in the backend-specific histogram.
    assert_eq!(h.total(DURATION_METRIC), 0);
    assert_eq!(buckets(h, SUCCESS_METRIC), vec![(0, 1)]);
    // Checking records in the store-type-specific histograms.
    assert_eq!(h.total(DURATION_METRIC_WITH_STORE_INFIX), 0);
    if has {
        assert_eq!(buckets(h, SUCCESS_METRIC_WITH_STORE_INFIX), vec![(0, 1)]);
    } else {
        assert!(buckets(h, SUCCESS_METRIC_WITH_STORE_INFIX).is_empty());
    }
    // Checking records in the overall histogram.
    assert_eq!(h.total(DURATION_OVERALL_METRIC), 0);
    assert_eq!(buckets(h, SUCCESS_OVERALL_METRIC), vec![(0, 1)]);
    // Checking the requests in the overall and backend-specific histogram.
    assert_eq!(
        buckets(h, SPECIFIC_METRIC),
        vec![(0, 1), (request_status, 1)]
    );
    assert_eq!(
        buckets(h, OVERALL_METRIC),
        vec![(0, 1), (request_status, 1)]
    );
    // Checking the requests in the store-type-specific histograms.
    if has {
        assert_eq!(
            buckets(h, SPECIFIC_METRIC_WITH_STORE_INFIX),
            vec![(0, 1), (request_status, 1)]
        );
    } else {
        assert!(buckets(h, SPECIFIC_METRIC_WITH_STORE_INFIX).is_empty());
    }
}

#[test]
fn record_metrics_cancelled_timeout_account() {
    record_metrics_cancelled(
        PasswordStoreAndroidBackendType::Account,
        SuccessStatus::CancelledTimeout,
        /* Timeout */ 1,
    );
}

#[test]
fn record_metrics_cancelled_timeout_none() {
    record_metrics_cancelled(
        PasswordStoreAndroidBackendType::None,
        SuccessStatus::CancelledTimeout,
        /* Timeout */ 1,
    );
}

#[test]
fn record_metrics_cancelled_pwd_sync_state_changed_account() {
    record_metrics_cancelled(
        PasswordStoreAndroidBackendType::Account,
        SuccessStatus::CancelledPwdSyncStateChanged,
        /* CancelledPwdSyncStateChanged */ 3,
    );
}

#[test]
fn record_metrics_cancelled_pwd_sync_state_changed_none() {
    record_metrics_cancelled(
        PasswordStoreAndroidBackendType::None,
        SuccessStatus::CancelledPwdSyncStateChanged,
        /* CancelledPwdSyncStateChanged */ 3,
    );
}
