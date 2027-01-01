// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/enterprise/device_trust/core/metrics_utils.{h,cc}`.
//!
//! The `base::UmaHistogram*` calls record into a [`Histograms`], and the
//! `base::TimeTicks::Now()` calls read a [`Clock`] that the caller passes in.

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeTicks};

use super::device_trust_common_types::{
    DeviceTrustError, DeviceTrustResponse, DtAttestationResult, DtcPolicyLevel, DtcPolicyLevelSet,
};

/// `DTAttestationFunnelStep`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DtAttestationFunnelStep {
    AttestationFlowStarted = 0,
    ChallengeReceived = 1,
    SignalsCollected = 2,
    ChallengeResponseSent = 3,
}

/// `kMaxValue` of `DTAttestationFunnelStep`.
pub const DT_ATTESTATION_FUNNEL_STEP_MAX_VALUE: DtAttestationFunnelStep =
    DtAttestationFunnelStep::ChallengeResponseSent;

/// `DTHandshakeResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DtHandshakeResult {
    Success = 0,
    Unknown = 1,
    Timeout = 2,
    FailedToParseChallenge = 3,
    FailedToCreateResponse = 4,
}

/// `kMaxValue` of `DTHandshakeResult`.
pub const DT_HANDSHAKE_RESULT_MAX_VALUE: DtHandshakeResult =
    DtHandshakeResult::FailedToCreateResponse;

/// `DTAttestationPolicyLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DtAttestationPolicyLevel {
    None = 0,
    Unknown = 1,
    Browser = 2,
    User = 3,
    UserAndBrowser = 4,
}

/// `kMaxValue` of `DTAttestationPolicyLevel`.
pub const DT_ATTESTATION_POLICY_LEVEL_MAX_VALUE: DtAttestationPolicyLevel =
    DtAttestationPolicyLevel::UserAndBrowser;

/// `DTOrigin`. Only ChromeOS has it in C++; it is ported on every system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DtOrigin {
    InSession = 0,
    LoginScreen = 1,
}

/// `kMaxValue` of `DTOrigin`.
pub const DT_ORIGIN_MAX_VALUE: DtOrigin = DtOrigin::LoginScreen;

/// `DTEnrollmentStatus` in the anonymous namespace of `metrics_utils.cc`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum DtEnrollmentStatus {
    Managed = 0,
    Unmanaged = 1,
}

/// `ResponseToResult`.
///
/// # Panics
///
/// Panics for the errors that the C++ `NOTREACHED()` covers: `TooManyRequests`,
/// `UrlNotAllowed`, `ServiceUnavailable` and `InvalidOrigin`. Those are
/// rejected before the handshake starts, so no handshake result exists for them.
fn response_to_result(response: &DeviceTrustResponse) -> DtHandshakeResult {
    let Some(error) = response.error else {
        return DtHandshakeResult::Success;
    };
    match error {
        DeviceTrustError::Unknown => DtHandshakeResult::Unknown,
        DeviceTrustError::Timeout => DtHandshakeResult::Timeout,
        DeviceTrustError::FailedToParseChallenge => DtHandshakeResult::FailedToParseChallenge,
        DeviceTrustError::FailedToCreateResponse => DtHandshakeResult::FailedToCreateResponse,
        DeviceTrustError::TooManyRequests
        | DeviceTrustError::UrlNotAllowed
        | DeviceTrustError::ServiceUnavailable
        | DeviceTrustError::InvalidOrigin => {
            // Admission and policy failures happen before the browser-server
            // handshake begins. Callers must not log handshake metrics for them.
            panic!("handshake metrics are not logged for admission failures");
        }
    }
}

/// `GetAttestationPolicyLevel`.
fn get_attestation_policy_level(levels: &DtcPolicyLevelSet) -> DtAttestationPolicyLevel {
    if levels.is_empty() {
        return DtAttestationPolicyLevel::None;
    }
    if levels.contains(&DtcPolicyLevel::Browser) {
        if levels.contains(&DtcPolicyLevel::User) {
            return DtAttestationPolicyLevel::UserAndBrowser;
        }
        return DtAttestationPolicyLevel::Browser;
    }
    if levels.contains(&DtcPolicyLevel::User) {
        return DtAttestationPolicyLevel::User;
    }
    DtAttestationPolicyLevel::Unknown
}

/// `LogAttestationFunnelStep`. The VLOG line is not written.
pub fn log_attestation_funnel_step(histograms: &Histograms, step: DtAttestationFunnelStep) {
    histograms.record(
        "Enterprise.DeviceTrust.Attestation.Funnel",
        i64::from(step as i32),
    );
}

/// `LogAttestationPolicyLevel`.
pub fn log_attestation_policy_level(histograms: &Histograms, levels: &DtcPolicyLevelSet) {
    histograms.record(
        "Enterprise.DeviceTrust.Attestation.PolicyLevel",
        i64::from(get_attestation_policy_level(levels) as i32),
    );
}

/// `LogAttestationResult`. The LOG(ERROR) line for a failure is not written.
pub fn log_attestation_result(histograms: &Histograms, result: DtAttestationResult) {
    histograms.record(
        "Enterprise.DeviceTrust.Attestation.Result",
        i64::from(result as i32),
    );
}

/// `LogDeviceTrustResponse`: the latency for the response, then the handshake
/// result.
pub fn log_device_trust_response(
    histograms: &Histograms,
    clock: &dyn Clock,
    response: &DeviceTrustResponse,
    start_time: TimeTicks,
) {
    let name = format!(
        "Enterprise.DeviceTrust.Attestation.ResponseLatency.{}",
        if response.error.is_some() {
            "Failure"
        } else {
            "Success"
        }
    );
    let latency = clock.now_ticks() - start_time;
    histograms.record(&name, latency.in_millis());
    histograms.record(
        "Enterprise.DeviceTrust.Handshake.Result",
        i64::from(response_to_result(response) as i32),
    );
}

/// `LogAttestationResponseHeaderSize`: a custom count from 1 to 32768 in 50
/// buckets. A size that does not fit in an `int` saturates.
pub fn log_attestation_response_header_size(histograms: &Histograms, size: usize) {
    let sample = i32::try_from(size).unwrap_or(i32::MAX);
    histograms.record(
        "Enterprise.DeviceTrust.Attestation.ResponseHeaderSize",
        i64::from(sample),
    );
}

/// `LogSignalsCollectionLatency`.
pub fn log_signals_collection_latency(
    histograms: &Histograms,
    clock: &dyn Clock,
    variant: &str,
    start_time: TimeTicks,
) {
    let name = format!("Enterprise.DeviceTrust.SignalsDecorator.Latency.{variant}");
    let latency = clock.now_ticks() - start_time;
    histograms.record(&name, latency.in_millis());
}

/// `LogOrigin`. Only ChromeOS has it in C++; it is ported on every system.
pub fn log_origin(histograms: &Histograms, origin: DtOrigin) {
    histograms.record("Enterprise.DeviceTrust.Origin", i64::from(origin as i32));
}

/// `LogEnrollmentStatus`. Only ChromeOS has it in C++; it is ported on every system.
pub fn log_enrollment_status(histograms: &Histograms, is_enterprise_managed: bool) {
    let status = if is_enterprise_managed {
        DtEnrollmentStatus::Managed
    } else {
        DtEnrollmentStatus::Unmanaged
    };
    histograms.record(
        "Enterprise.DeviceTrust.EnrollmentStatus",
        i64::from(status as i32),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{TestClock, TimeDelta};
    use std::collections::BTreeSet;

    #[test]
    fn policy_level() {
        let none = DtcPolicyLevelSet::new();
        assert_eq!(
            DtAttestationPolicyLevel::None,
            get_attestation_policy_level(&none)
        );
        let browser = BTreeSet::from([DtcPolicyLevel::Browser]);
        assert_eq!(
            DtAttestationPolicyLevel::Browser,
            get_attestation_policy_level(&browser)
        );
        let user = BTreeSet::from([DtcPolicyLevel::User]);
        assert_eq!(
            DtAttestationPolicyLevel::User,
            get_attestation_policy_level(&user)
        );
        let both = BTreeSet::from([DtcPolicyLevel::Browser, DtcPolicyLevel::User]);
        assert_eq!(
            DtAttestationPolicyLevel::UserAndBrowser,
            get_attestation_policy_level(&both)
        );
    }

    #[test]
    fn response_results() {
        let ok = DeviceTrustResponse::default();
        assert_eq!(DtHandshakeResult::Success, response_to_result(&ok));
        let cases = [
            (DeviceTrustError::Unknown, DtHandshakeResult::Unknown),
            (DeviceTrustError::Timeout, DtHandshakeResult::Timeout),
            (
                DeviceTrustError::FailedToParseChallenge,
                DtHandshakeResult::FailedToParseChallenge,
            ),
            (
                DeviceTrustError::FailedToCreateResponse,
                DtHandshakeResult::FailedToCreateResponse,
            ),
        ];
        for (error, expected) in cases {
            let response = DeviceTrustResponse {
                error: Some(error),
                ..Default::default()
            };
            assert_eq!(expected, response_to_result(&response));
        }
    }

    #[test]
    #[should_panic]
    fn admission_error_is_not_logged() {
        let response = DeviceTrustResponse {
            error: Some(DeviceTrustError::TooManyRequests),
            ..Default::default()
        };
        let _ = response_to_result(&response);
    }

    #[test]
    fn funnel_policy_and_result_samples() {
        let histograms = Histograms::default();
        log_attestation_funnel_step(&histograms, DtAttestationFunnelStep::SignalsCollected);
        assert_eq!(
            vec![2],
            histograms.samples("Enterprise.DeviceTrust.Attestation.Funnel")
        );
        let levels = BTreeSet::from([DtcPolicyLevel::User]);
        log_attestation_policy_level(&histograms, &levels);
        assert_eq!(
            vec![3],
            histograms.samples("Enterprise.DeviceTrust.Attestation.PolicyLevel")
        );
        log_attestation_result(&histograms, DtAttestationResult::SuccessNoSignature);
        assert_eq!(
            vec![11],
            histograms.samples("Enterprise.DeviceTrust.Attestation.Result")
        );
    }

    #[test]
    fn device_trust_response_latency() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let start = clock.now_ticks();
        clock.advance(TimeDelta::from_millis(250));
        let response = DeviceTrustResponse {
            error: Some(DeviceTrustError::Timeout),
            ..Default::default()
        };
        log_device_trust_response(&histograms, &clock, &response, start);
        assert_eq!(
            vec![250],
            histograms.samples("Enterprise.DeviceTrust.Attestation.ResponseLatency.Failure")
        );
        assert!(histograms
            .samples("Enterprise.DeviceTrust.Attestation.ResponseLatency.Success")
            .is_empty());
        assert_eq!(
            vec![2],
            histograms.samples("Enterprise.DeviceTrust.Handshake.Result")
        );
    }

    #[test]
    fn header_size_saturates() {
        let histograms = Histograms::default();
        log_attestation_response_header_size(&histograms, 8192);
        log_attestation_response_header_size(&histograms, usize::MAX);
        assert_eq!(
            vec![8192, i64::from(i32::MAX)],
            histograms.samples("Enterprise.DeviceTrust.Attestation.ResponseHeaderSize")
        );
    }

    #[test]
    fn signals_latency_and_chromeos_metrics() {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let start = clock.now_ticks();
        clock.advance(TimeDelta::from_millis(7));
        log_signals_collection_latency(&histograms, &clock, "Browser", start);
        assert_eq!(
            vec![7],
            histograms.samples("Enterprise.DeviceTrust.SignalsDecorator.Latency.Browser")
        );
        log_origin(&histograms, DtOrigin::LoginScreen);
        assert_eq!(vec![1], histograms.samples("Enterprise.DeviceTrust.Origin"));
        log_enrollment_status(&histograms, false);
        assert_eq!(
            vec![1],
            histograms.samples("Enterprise.DeviceTrust.EnrollmentStatus")
        );
    }
}
