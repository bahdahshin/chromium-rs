// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `DeviceManagementServiceFailedRequestTest` in
//! `device_management_service_unittest.cc`: every kind of request answers with
//! an erroneous response, and the job reports the status of the mapping
//! (`MapNetErrorAndResponseToDMStatus`, Linux branch).
//!
//! The C++ parameter list is expanded the same way: a row whose status depends
//! on `kCbcmRequireErrorDetailForUnenrollment` gives one case with the feature
//! on and one with it off.

use chromium_base::feature::FeatureList;
use chromium_base::time::TimeDelta;
use chromium_proto::components::policy::proto::device_management_backend::{
    DeviceManagementErrorDetail, DeviceManagementResponse,
};
use chromium_proto::wire::Message;
use components_policy_s1::cloud_policy_constants::DeviceManagementStatus;
use components_policy_s1::dm_auth::DMAuth;
use components_policy_s2::features::CBCM_REQUIRE_ERROR_DETAIL_FOR_UNENROLLMENT;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_TIMED_OUT, OK};

use super::super::*;
use super::{Event, Fixture, RetryMethod};

/// `FailedRequestParams`.
#[derive(Clone)]
struct FailedRequestParams {
    /// The status when the feature is on, or when there is no other status.
    expected_status: DeviceManagementStatus,
    /// The status when the feature is off, if it differs.
    expected_status_feature_disabled: Option<DeviceManagementStatus>,
    net_error: i32,
    http_status: i32,
    response: Vec<u8>,
    feature_enabled: bool,
}

impl FailedRequestParams {
    /// `GetExpectedStatus()`.
    fn get_expected_status(&self) -> DeviceManagementStatus {
        if !self.feature_enabled {
            return self
                .expected_status_feature_disabled
                .unwrap_or(self.expected_status);
        }
        self.expected_status
    }
}

/// A row of the C++ table, before the feature expansion.
fn row(
    expected_status: DeviceManagementStatus,
    net_error: i32,
    http_status: i32,
    response: &[u8],
) -> FailedRequestParams {
    FailedRequestParams {
        expected_status,
        expected_status_feature_disabled: None,
        net_error,
        http_status,
        response: response.to_vec(),
        feature_enabled: false,
    }
}

/// `GenerateResponseWithErrorDetail`: a serialized response with one error detail.
fn response_with_error_detail(detail: DeviceManagementErrorDetail) -> Vec<u8> {
    let mut response = DeviceManagementResponse::default();
    response.error_detail.push(detail);
    response.encode()
}

/// `kResponseEmpty`: an empty response, as a serialized field with value 0.
const RESPONSE_EMPTY: &[u8] = b"\x08\x00";

/// `GetFailedRequestParamsList()`, with the Linux values of the
/// `IS_CHROMEOS` branches.
fn failed_request_params_list() -> Vec<FailedRequestParams> {
    use DeviceManagementStatus as S;
    let rows = vec![
        row(S::DmStatusRequestFailed, ERR_FAILED, 0, b""),
        row(S::DmStatusRequestFailed, ERR_TIMED_OUT, 0, b""),
        row(S::DmStatusHttpStatusError, OK, 666, RESPONSE_EMPTY),
        row(
            S::DmStatusServiceManagementNotSupported,
            OK,
            403,
            RESPONSE_EMPTY,
        ),
        row(
            S::DmStatusServiceInvalidSerialNumber,
            OK,
            405,
            RESPONSE_EMPTY,
        ),
        row(S::DmStatusServiceDeviceIdConflict, OK, 409, RESPONSE_EMPTY),
        // 410 depends on the feature and on the error details of the body.
        FailedRequestParams {
            expected_status_feature_disabled: Some(S::DmStatusServiceDeviceNotFound),
            ..row(S::DmStatusHttpStatusError, OK, 410, RESPONSE_EMPTY)
        },
        FailedRequestParams {
            expected_status_feature_disabled: Some(S::DmStatusServiceDeviceNotFound),
            ..row(S::DmStatusHttpStatusError, OK, 410, b"bad response")
        },
        FailedRequestParams {
            expected_status_feature_disabled: Some(S::DmStatusServiceDeviceNotFound),
            ..row(
                S::DmStatusHttpStatusError,
                OK,
                410,
                &response_with_error_detail(DeviceManagementErrorDetail::NO_ERROR_DETAIL),
            )
        },
        row(
            S::DmStatusServiceDeviceNotFound,
            OK,
            410,
            &response_with_error_detail(
                DeviceManagementErrorDetail::CBCM_DELETION_POLICY_PREFERENCE_INVALIDATE_TOKEN,
            ),
        ),
        row(
            S::DmStatusServiceDeviceNeedsReset,
            OK,
            410,
            &response_with_error_detail(
                DeviceManagementErrorDetail::CBCM_DELETION_POLICY_PREFERENCE_DELETE_TOKEN,
            ),
        ),
        row(
            S::DmStatusServiceManagementTokenInvalid,
            OK,
            401,
            RESPONSE_EMPTY,
        ),
        row(S::DmStatusRequestInvalid, OK, 400, RESPONSE_EMPTY),
        row(S::DmStatusTemporaryUnavailable, OK, 404, RESPONSE_EMPTY),
        row(S::DmStatusServiceActivationPending, OK, 412, RESPONSE_EMPTY),
        row(S::DmStatusServiceMissingLicenses, OK, 402, RESPONSE_EMPTY),
        row(
            S::DmStatusServiceConsumerAccountWithPackagedLicense,
            OK,
            417,
            RESPONSE_EMPTY,
        ),
        row(
            S::DmStatusServiceEnterpriseAccountIsNotEligibleToEnroll,
            OK,
            905,
            RESPONSE_EMPTY,
        ),
        row(
            S::DmStatusServiceEnterpriseTosHasNotBeenAccepted,
            OK,
            906,
            RESPONSE_EMPTY,
        ),
        row(
            S::DmStatusServiceIllegalAccountForPackagedEduLicense,
            OK,
            907,
            RESPONSE_EMPTY,
        ),
        row(S::DmStatusRequestTooLarge, OK, 413, RESPONSE_EMPTY),
        row(
            S::DmStatusServiceInvalidPackagedDeviceForKiosk,
            OK,
            418,
            RESPONSE_EMPTY,
        ),
        row(
            S::DmStatusServiceOrgUnitEnrollmentLimitExceeeded,
            OK,
            419,
            RESPONSE_EMPTY,
        ),
        row(S::DmStatusServiceTooManyRequests, OK, 429, RESPONSE_EMPTY),
    ];
    // Every row runs with the feature on. A row with another status when it is
    // off also runs with the feature off.
    let mut all = Vec::new();
    for param in rows {
        let enabled = FailedRequestParams {
            feature_enabled: true,
            ..param.clone()
        };
        let disabled_status = param.expected_status_feature_disabled;
        all.push(enabled);
        if disabled_status.is_some() {
            all.push(FailedRequestParams {
                feature_enabled: false,
                ..param
            });
        }
    }
    all
}

/// The fixture of one case: the feature is set as in `params`.
fn fixture_for(params: &FailedRequestParams) -> Fixture {
    let mut features = FeatureList::default();
    features.set_enabled(
        &CBCM_REQUIRE_ERROR_DETAIL_FOR_UNENROLLMENT,
        params.feature_enabled,
    );
    let fixture = Fixture::with_features(features, true);
    fixture.service.set_retry_delay_for_testing(0);
    fixture
}

/// The body of one `TEST_P`: start the job, answer with the parameters of the
/// case, and check the callbacks.
fn run_case(params: &FailedRequestParams, start: fn(&mut Fixture) -> Job) {
    let mut fixture = fixture_for(params);
    let job = start(&mut fixture);
    assert_eq!(fixture.loader.pending_count(), 1, "a request is pending");

    fixture.send_response(
        params.net_error,
        params.http_status,
        &params.response,
        0,
        "",
        false,
    );
    let events = fixture.take_events();
    assert_eq!(
        events,
        vec![
            Event::ShouldJobRetry {
                response_code: params.http_status,
                body: params.response.clone(),
            },
            Event::JobDone {
                status: params.get_expected_status(),
                net_error: params.net_error,
                body: params.response.clone(),
            },
        ],
        "callbacks of the job"
    );
    drop(job);
}

/// Runs `start` with every case of the parameter list.
fn run_all_cases(start: fn(&mut Fixture) -> Job) {
    for params in failed_request_params_list() {
        run_case(&params, start);
    }
}

// The job of each `TEST_P`. The payloads are empty, as in the C++ tests.
// `Job` is the type that `Fixture::start_*` returns.

#[test]
fn register_request() {
    run_all_cases(|f| {
        f.start_job(
            JobType::Registration,
            DMAuth::no_auth(),
            Some("oauth-token"),
            b"",
            RetryMethod::NoRetry,
            TimeDelta::ZERO,
        )
    });
}

#[test]
fn cert_based_register_request() {
    run_all_cases(|f| {
        f.start_job(
            JobType::CertBasedRegistration,
            DMAuth::no_auth(),
            None,
            b"",
            RetryMethod::NoRetry,
            TimeDelta::ZERO,
        )
    });
}

#[test]
fn browser_registration_request() {
    run_all_cases(|f| f.start_browser_registration_job(b"", RetryMethod::NoRetry, TimeDelta::ZERO));
}

#[test]
fn policy_agent_registration_request() {
    run_all_cases(|f| {
        f.start_job(
            JobType::PolicyAgentRegistration,
            DMAuth::from_enrollment_token("enrollment_token"),
            None,
            b"",
            RetryMethod::NoRetry,
            TimeDelta::ZERO,
        )
    });
}

#[test]
fn oidc_enrollment_request() {
    run_all_cases(|f| f.start_oidc_enrollment_job());
}

#[test]
fn api_auth_code_fetch_request() {
    run_all_cases(|f| {
        f.start_job(
            JobType::ApiAuthCodeFetch,
            DMAuth::no_auth(),
            Some("oauth-token"),
            b"",
            RetryMethod::NoRetry,
            TimeDelta::ZERO,
        )
    });
}

#[test]
fn policy_request() {
    run_all_cases(|f| f.start_policy_fetch_job(b"", RetryMethod::NoRetry));
}

#[test]
fn auto_enrollment_request() {
    run_all_cases(|f| {
        f.start_job(
            JobType::AutoEnrollment,
            DMAuth::no_auth(),
            None,
            b"",
            RetryMethod::NoRetry,
            TimeDelta::ZERO,
        )
    });
}
