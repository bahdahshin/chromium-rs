// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the `DeviceManagementServiceTestWithTimeManipulation` and
//! `DeviceManagementServiceConfigRetryHistogramTest` cases that the service
//! itself decides: the retries of HTTP status codes that the configuration
//! asks for, their backoff, and the `Enterprise.DMServerConfigRetryResult`
//! samples.
//!
//! The configuration of the C++ tests is a `RegistrationJobConfiguration`. Its
//! retry decision is `DMServerJobConfiguration::ShouldRetry`, which is
//! [`TestConfig`] with `retryable_codes`. The request is not a protobuf here,
//! so the payload is a fixed byte string, and the success response is a fixed
//! body. The protobuf-level changes of `RegistrationJobConfiguration::OnBeforeRetry`
//! are not modelled, and the histogram and retry-count expectations do not
//! depend on them.

use chromium_base::time::TimeDelta;
use components_policy_s1::cloud_policy_constants::DeviceManagementStatus;
use components_policy_s1::dm_auth::DMAuth;
use net_base_s2::net_error_list::{ERR_CONNECTION_REFUSED, ERR_NETWORK_CHANGED, ERR_TIMED_OUT};

use super::super::service::Job;
use super::*;

/// `kEnrollmentToken` of the C++ tests.
const PAYLOAD: &[u8] = b"signed-request-data";

/// `DeviceManagementServiceTestWithTimeManipulation`: 30s timeouts.
const TIMEOUT_TEST_DURATION_MS: i64 = 30_000;

/// The backoff bounds of the three retries: `[5s, 10s)`, `[10s, 20s)` and
/// `[20s, 40s)`, with a 10s base delay and 50% downward jitter.
const RETRY_DELAY_BOUNDS_MS: [(i64, i64); 3] =
    [(5_000, 10_000), (10_000, 20_000), (20_000, 40_000)];

/// The histograms of `CertBasedRegistration`.
const CERT_BASED_RESULT_HISTOGRAM: &str =
    "Enterprise.DMServerConfigRetryResult.CertBasedRegistration";
const CERT_BASED_RETRY_CODE_HISTOGRAM: &str =
    "Enterprise.DMServerRetryResponseCode.CertBasedRegistration";

/// The `DMServerConfigRetryResult` sample of a histogram.
fn result_sample(result: DMServerConfigRetryResult) -> i64 {
    i64::from(result as i32)
}

impl Fixture {
    /// `StartJob` of a configuration that retries the given HTTP status codes.
    fn start_retrying_job(
        &mut self,
        job_type: JobType,
        auth: DMAuth,
        oauth_token: Option<&str>,
        payload: &[u8],
        retryable_codes: &[i32],
        timeout: TimeDelta,
    ) -> Job {
        self.last_job_type = get_job_type_as_string(job_type).to_owned();
        let config = TestConfig {
            base: JobConfigurationBase::new(job_type, auth, oauth_token.map(str::to_owned), false),
            loader: self.loader.clone(),
            payload: payload.to_vec(),
            should_retry_response: RetryMethod::NoRetry,
            timeout: (timeout.in_micros() != 0).then_some(timeout),
            retryable_codes: Some(retryable_codes.to_vec()),
            require_error_detail: false,
            events: self.events.clone(),
            on_done: self.on_done.clone(),
        };
        self.service.create_job(Box::new(config))
    }

    /// `SendResponse(net::OK, 429, "")` `count` times, each answered by the
    /// request that is pending.
    fn send_http_429(&mut self, count: usize) {
        for _ in 0..count {
            self.send_response(
                OK,
                DeviceManagementService::TOO_MANY_REQUESTS,
                b"",
                0,
                "",
                false,
            );
        }
    }

    /// `SendResponse(net::ERR_NETWORK_CHANGED, 0, "")` `count` times.
    fn send_network_changed(&mut self, count: usize) {
        for _ in 0..count {
            self.send_response(ERR_NETWORK_CHANGED, 0, b"", 0, "", false);
        }
    }

    /// `SendRegisterSuccessResponse()`: an HTTP 200 with a body.
    fn send_success(&mut self) {
        self.send_response(
            OK,
            DeviceManagementService::SUCCESS,
            b"register-response",
            0,
            "",
            false,
        );
    }

    /// Whether a job finished in the events so far.
    fn job_done_in(events: &[Event]) -> bool {
        events.iter().any(|e| matches!(e, Event::JobDone { .. }))
    }
}

/// `TEST_F(DeviceManagementServiceTestWithTimeManipulation,
/// OidcEnrollmentRequestWithTimeout)`.
#[test]
fn oidc_enrollment_request_with_timeout() {
    let mut fixture = Fixture::new();
    let timeout = TimeDelta::from_millis(TIMEOUT_TEST_DURATION_MS);
    let request_job = fixture.start_job(
        JobType::OidcRegistration,
        DMAuth::from_oidc_response("id-token"),
        Some(O_AUTH_TOKEN),
        b"",
        RetryMethod::NoRetry,
        timeout,
    );
    assert_eq!(fixture.loader.pending_count(), 1);

    // Fast forward 30+ seconds. The enrollment times out, and the job fails.
    fixture
        .queue
        .fast_forward_by(TimeDelta::from_millis(TIMEOUT_TEST_DURATION_MS + 1000));
    let done: Vec<Event> = fixture
        .take_events()
        .into_iter()
        .filter(|e| matches!(e, Event::JobDone { .. }))
        .collect();
    assert_eq!(
        done,
        vec![Event::JobDone {
            status: DeviceManagementStatus::DmStatusRequestFailed,
            net_error: ERR_TIMED_OUT,
            body: Vec::new(),
        }]
    );
    drop(request_job);
}

/// `RetryableHttpStatusBackoffAndExhaustion`.
#[test]
fn retryable_http_status_backoff_and_exhaustion() {
    let mut fixture = Fixture::new();
    fixture.service.set_retry_delay_for_testing(10_000);
    let request_job = fixture.start_retrying_job(
        JobType::CertBasedRegistration,
        DMAuth::no_auth(),
        None,
        PAYLOAD,
        &[DeviceManagementService::TOO_MANY_REQUESTS],
        TimeDelta::ZERO,
    );

    // Up to kMaxRetries (3) retries, each one after its backoff.
    for (min_ms, max_ms) in RETRY_DELAY_BOUNDS_MS {
        assert_eq!(fixture.loader.pending_count(), 1);
        assert_eq!(fixture.loader.payload_at(0).as_deref(), Some(PAYLOAD));

        fixture.send_http_429(1);
        assert!(!Fixture::job_done_in(&fixture.take_events()));
        assert_eq!(fixture.loader.pending_count(), 0);

        fixture
            .queue
            .fast_forward_by(TimeDelta::from_millis(min_ms - 1));
        assert_eq!(fixture.loader.pending_count(), 0);

        fixture
            .queue
            .fast_forward_by(TimeDelta::from_millis(max_ms - min_ms + 1));
    }

    // The final attempt, after all the retries are exhausted.
    assert_eq!(fixture.loader.pending_count(), 1);
    assert_eq!(fixture.loader.payload_at(0).as_deref(), Some(PAYLOAD));
    fixture.send_http_429(1);
    assert_eq!(
        fixture.take_events().last(),
        Some(&Event::JobDone {
            status: DeviceManagementStatus::DmStatusServiceTooManyRequests,
            net_error: OK,
            body: Vec::new(),
        })
    );
    drop(request_job);
}

/// `RetryableHttpStatusDoesNotRetryNonMatchingStatusCode`.
#[test]
fn retryable_http_status_does_not_retry_non_matching_status_code() {
    let mut fixture = Fixture::new();
    fixture.service.set_retry_delay_for_testing(10_000);
    let request_job = fixture.start_retrying_job(
        JobType::CertBasedRegistration,
        DMAuth::no_auth(),
        None,
        PAYLOAD,
        &[DeviceManagementService::TOO_MANY_REQUESTS],
        TimeDelta::ZERO,
    );

    // First attempt throttled (429) schedules retry 1.
    assert_eq!(fixture.loader.pending_count(), 1);
    fixture.send_http_429(1);
    fixture
        .queue
        .fast_forward_by(TimeDelta::from_millis(10_000));

    // The second attempt fails with HTTP 503, which is not retryable: the job
    // fails at once, without another retry.
    assert_eq!(fixture.loader.pending_count(), 1);
    fixture.send_response(
        OK,
        DeviceManagementService::SERVICE_UNAVAILABLE,
        b"",
        0,
        "",
        false,
    );
    assert_eq!(fixture.loader.pending_count(), 0);
    assert_eq!(
        fixture.take_events().last(),
        Some(&Event::JobDone {
            status: DeviceManagementStatus::DmStatusTemporaryUnavailable,
            net_error: OK,
            body: Vec::new(),
        })
    );
    drop(request_job);
}

/// `RetryableHttpStatusCancelDuringBackoff`.
#[test]
fn retryable_http_status_cancel_during_backoff() {
    let mut fixture = Fixture::new();
    fixture.service.set_retry_delay_for_testing(10_000);
    let request_job = fixture.start_retrying_job(
        JobType::CertBasedRegistration,
        DMAuth::no_auth(),
        None,
        PAYLOAD,
        &[DeviceManagementService::TOO_MANY_REQUESTS],
        TimeDelta::ZERO,
    );

    assert_eq!(fixture.loader.pending_count(), 1);
    fixture.send_http_429(1);
    assert_eq!(fixture.loader.pending_count(), 0);

    // Cancel while the retry timer is pending.
    drop(request_job);
    fixture.queue.fast_forward_by(TimeDelta::from_secs(60));
    assert_eq!(fixture.loader.pending_count(), 0);
    assert!(!Fixture::job_done_in(&fixture.take_events()));
}

/// `ConfigDrivenRetryUsesJitteredBackoffAndCapsAtMaxRetries`.
#[test]
fn config_driven_retry_uses_jittered_backoff_and_caps_at_max_retries() {
    let mut fixture = Fixture::new();
    fixture.service.set_retry_delay_for_testing(10_000);
    let request_job = fixture.start_registration_job(b"", RetryMethod::RetryWithDelay);

    // Each HTTP 200 asks the configuration, which retries after a backoff.
    for (min_ms, max_ms) in RETRY_DELAY_BOUNDS_MS {
        assert_eq!(fixture.loader.pending_count(), 1);
        fixture.send_response_ok(DeviceManagementService::SUCCESS, b"");
        assert_eq!(fixture.loader.pending_count(), 0);

        fixture
            .queue
            .fast_forward_by(TimeDelta::from_millis(min_ms - 1));
        assert_eq!(fixture.loader.pending_count(), 0);

        fixture
            .queue
            .fast_forward_by(TimeDelta::from_millis(max_ms - min_ms + 1));
    }

    // The fourth response reaches kMaxRetries and completes the job.
    assert_eq!(fixture.loader.pending_count(), 1);
    fixture.expected_retry_count = i64::from(DeviceManagementService::MAX_RETRIES);
    fixture.send_response_ok(DeviceManagementService::SUCCESS, b"");
    assert_eq!(fixture.loader.pending_count(), 0);

    let events = fixture.take_events();
    let should_retry = events
        .iter()
        .filter(|e| {
            matches!(
                e,
                Event::ShouldJobRetry {
                    response_code: 200,
                    ..
                }
            )
        })
        .count();
    let retry = events
        .iter()
        .filter(|e| {
            matches!(
                e,
                Event::JobRetry {
                    response_code: 200,
                    ..
                }
            )
        })
        .count();
    assert_eq!(should_retry, DeviceManagementService::MAX_RETRIES as usize);
    assert_eq!(retry, DeviceManagementService::MAX_RETRIES as usize);
    assert_eq!(
        events.last(),
        Some(&Event::JobDone {
            status: DeviceManagementStatus::DmStatusSuccess,
            net_error: OK,
            body: Vec::new(),
        })
    );
    drop(request_job);
}

/// `DeviceManagementServiceConfigRetryHistogramTest`: a job of the cert-based
/// registration, which retries HTTP 429.
fn start_histogram_job(fixture: &mut Fixture) -> Job {
    fixture.start_retrying_job(
        JobType::CertBasedRegistration,
        DMAuth::no_auth(),
        None,
        PAYLOAD,
        &[DeviceManagementService::TOO_MANY_REQUESTS],
        TimeDelta::ZERO,
    )
}

/// `DeviceManagementServiceConfigRetryHistogramTest, NetworkOnlyRetries`.
#[test]
fn config_retry_histogram_network_only_retries() {
    let mut fixture = Fixture::new();
    let _job = start_histogram_job(&mut fixture);
    fixture.send_network_changed(2);
    fixture.send_success();

    fixture.expected_retry_count = 2;
    assert_eq!(
        fixture.take_events().last(),
        Some(&Event::JobDone {
            status: DeviceManagementStatus::DmStatusSuccess,
            net_error: OK,
            body: b"register-response".to_vec(),
        })
    );
    assert!(fixture
        .histograms
        .samples(CERT_BASED_RESULT_HISTOGRAM)
        .is_empty());
    assert!(fixture
        .histograms
        .samples(CERT_BASED_RETRY_CODE_HISTOGRAM)
        .is_empty());
}

/// `DeviceManagementServiceConfigRetryHistogramTest, SuccessAfter1Retry`.
#[test]
fn config_retry_histogram_success_after_1_retry() {
    let mut fixture = Fixture::new();
    let _job = start_histogram_job(&mut fixture);
    fixture.send_http_429(1);
    fixture.send_success();

    fixture.expected_retry_count = 1;
    fixture.take_events();
    assert_eq!(
        fixture.histograms.samples(CERT_BASED_RESULT_HISTOGRAM),
        vec![result_sample(
            DMServerConfigRetryResult::SucceededAfter1Retry
        )]
    );
    assert_eq!(
        fixture.histograms.samples(CERT_BASED_RETRY_CODE_HISTOGRAM),
        vec![i64::from(DeviceManagementService::TOO_MANY_REQUESTS)]
    );
}

/// `DeviceManagementServiceConfigRetryHistogramTest, SuccessAfter2Retries`.
#[test]
fn config_retry_histogram_success_after_2_retries() {
    let mut fixture = Fixture::new();
    let _job = start_histogram_job(&mut fixture);
    fixture.send_http_429(2);
    fixture.send_success();

    fixture.expected_retry_count = 2;
    fixture.take_events();
    assert_eq!(
        fixture.histograms.samples(CERT_BASED_RESULT_HISTOGRAM),
        vec![result_sample(
            DMServerConfigRetryResult::SucceededAfter2Retries
        )]
    );
    let code = i64::from(DeviceManagementService::TOO_MANY_REQUESTS);
    assert_eq!(
        fixture.histograms.samples(CERT_BASED_RETRY_CODE_HISTOGRAM),
        vec![code, code]
    );
}

/// `DeviceManagementServiceConfigRetryHistogramTest, CombinedConnectionAndConfigRetries`.
#[test]
fn config_retry_histogram_combined_connection_and_config_retries() {
    let mut fixture = Fixture::new();
    let _job = start_histogram_job(&mut fixture);
    let max = usize::try_from(DeviceManagementService::MAX_RETRIES).unwrap_or(0);
    fixture.send_network_changed(max);
    fixture.send_http_429(max);
    fixture.send_success();

    fixture.expected_retry_count = 2 * i64::from(DeviceManagementService::MAX_RETRIES);
    fixture.take_events();
    assert_eq!(
        fixture.histograms.samples(CERT_BASED_RESULT_HISTOGRAM),
        vec![result_sample(
            DMServerConfigRetryResult::SucceededAfter3Retries
        )]
    );
    let code = i64::from(DeviceManagementService::TOO_MANY_REQUESTS);
    assert_eq!(
        fixture.histograms.samples(CERT_BASED_RETRY_CODE_HISTOGRAM),
        vec![code; max]
    );
}

/// `DeviceManagementServiceConfigRetryHistogramTest, FailureOnExhaustion`.
#[test]
fn config_retry_histogram_failure_on_exhaustion() {
    let mut fixture = Fixture::new();
    let _job = start_histogram_job(&mut fixture);
    let attempts = usize::try_from(DeviceManagementService::MAX_RETRIES).unwrap_or(0) + 1;
    fixture.send_http_429(attempts);

    assert_eq!(
        fixture.take_events().last(),
        Some(&Event::JobDone {
            status: DeviceManagementStatus::DmStatusServiceTooManyRequests,
            net_error: OK,
            body: Vec::new(),
        })
    );
    assert_eq!(
        fixture.histograms.samples(CERT_BASED_RESULT_HISTOGRAM),
        vec![result_sample(DMServerConfigRetryResult::Failed)]
    );
    let code = i64::from(DeviceManagementService::TOO_MANY_REQUESTS);
    assert_eq!(
        fixture.histograms.samples(CERT_BASED_RETRY_CODE_HISTOGRAM),
        vec![code; attempts - 1]
    );
    assert_eq!(
        fixture
            .histograms
            .samples("Enterprise.DMServerResponseCode.CertBasedRegistration"),
        vec![code]
    );
    // `take_events` above has checked the request metric of the finished job.
}

/// `DeviceManagementServiceConfigRetryHistogramTest, FailureOnSubsequentNetworkError`.
#[test]
fn config_retry_histogram_failure_on_subsequent_network_error() {
    let mut fixture = Fixture::new();
    let _job = start_histogram_job(&mut fixture);
    fixture.send_http_429(1);
    fixture.send_response(ERR_CONNECTION_REFUSED, 0, b"", 0, "", false);

    assert_eq!(
        fixture.take_events().last(),
        Some(&Event::JobDone {
            status: DeviceManagementStatus::DmStatusRequestFailed,
            net_error: ERR_CONNECTION_REFUSED,
            body: Vec::new(),
        })
    );
    assert_eq!(
        fixture.histograms.samples(CERT_BASED_RESULT_HISTOGRAM),
        vec![result_sample(DMServerConfigRetryResult::Failed)]
    );
    let code = i64::from(DeviceManagementService::TOO_MANY_REQUESTS);
    assert_eq!(
        fixture.histograms.samples(CERT_BASED_RETRY_CODE_HISTOGRAM),
        vec![code]
    );
    // `take_events` above has checked the request metric of the finished job.
}

/// `RetryableHttpStatusRecoversOnRetry`: two HTTP 429 responses, each followed
/// by a retry after its delay, then a success. The C++ test also checks the
/// protobuf payload of the retries, which `RegistrationJobConfiguration` builds
/// in `dmserver_job_configurations.cc`; that check is not made here. The
/// success body is a placeholder, not a serialized register response.
#[test]
fn retryable_http_status_recovers_on_retry() {
    let mut fixture = Fixture::new();
    fixture.service.set_retry_delay_for_testing(10_000);
    let request_job = fixture.start_retrying_job(
        JobType::TokenBasedDeviceRegistration,
        DMAuth::from_enrollment_token("enrollment_token"),
        None,
        PAYLOAD,
        &[DeviceManagementService::TOO_MANY_REQUESTS],
        TimeDelta::ZERO,
    );

    // Two HTTP 429 responses, the second retry after a doubled delay.
    assert_eq!(fixture.loader.pending_count(), 1);
    fixture.send_http_429(1);
    assert!(!Fixture::job_done_in(&fixture.take_events()));
    fixture
        .queue
        .fast_forward_by(TimeDelta::from_millis(10_000));

    assert_eq!(fixture.loader.pending_count(), 1);
    fixture.send_http_429(1);
    assert!(!Fixture::job_done_in(&fixture.take_events()));
    fixture
        .queue
        .fast_forward_by(TimeDelta::from_millis(20_000));

    // The retry succeeds.
    assert_eq!(fixture.loader.pending_count(), 1);
    let body = b"success".to_vec();
    fixture.send_response_ok(200, &body);
    fixture.expected_retry_count = 2;
    assert_eq!(
        fixture.take_events().last(),
        Some(&Event::JobDone {
            status: DeviceManagementStatus::DmStatusSuccess,
            net_error: OK,
            body,
        })
    );
    drop(request_job);
}
