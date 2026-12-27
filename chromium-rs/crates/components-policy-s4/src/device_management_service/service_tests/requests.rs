// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the request-building cases of `DeviceManagementServiceTest` in
//! `device_management_service_unittest.cc`, for the parts that the service
//! and [`JobConfigurationBase`] own: the URL scheme, host and path, the upload
//! body, the `Authorization` header and the callbacks.
//!
//! The C++ `CheckURLAndQueryParams` also checks the query string (`request`,
//! `deviceid`, `devicetype`, `apptype`, `critical`, `retry`, `lastError`,
//! `profileid`). `DMServerJobConfiguration::GetURL` in
//! `dmserver_job_configurations.cc` adds those, and they are not checked here.

use chromium_base::time::TimeDelta;
use chromium_proto::components::policy::proto::device_management_backend::{
    DeviceManagementRequest, DeviceManagementResponse, DeviceRegisterResponse,
    DeviceServiceApiAccessResponse, RenewDmTokenRequest, RenewDmTokenResponse,
};
use chromium_proto::wire::Message;
use components_policy_s1::cloud_policy_constants::DeviceManagementStatus;
use components_policy_s1::dm_auth::DMAuth;
use net_base_s2::net_error_list::OK;

use super::super::*;
use super::{Event, Fixture, RetryMethod, SERVICE_URL};

const DM_TOKEN: &str = "device-management-token";
const ROBOT_AUTH_CODE: &str = "robot-oauth-auth-code";
const OIDC_ID_TOKEN: &str = "id-token";
const OAUTH_TOKEN: &str = "oauth-token";
const ENROLLMENT_TOKEN: &str = "enrollment_token";

/// The serialized `DeviceManagementResponse` with a register response.
fn register_response() -> Vec<u8> {
    let response = DeviceManagementResponse {
        register_response: Some(DeviceRegisterResponse {
            device_management_token: Some(DM_TOKEN.to_owned()),
            ..Default::default()
        }),
        ..Default::default()
    };
    response.encode()
}

/// The serialized `DeviceManagementResponse` with an API authorization response.
fn api_access_response() -> Vec<u8> {
    let response = DeviceManagementResponse {
        service_api_access_response: Some(DeviceServiceApiAccessResponse {
            auth_code: Some(ROBOT_AUTH_CODE.to_owned()),
            ..Default::default()
        }),
        ..Default::default()
    };
    response.encode()
}

/// The serialized `DeviceManagementResponse` with a renewed token.
fn renew_dm_token_response() -> Vec<u8> {
    let response = DeviceManagementResponse {
        renew_dm_token_response: Some(RenewDmTokenResponse {
            device_management_token: Some(DM_TOKEN.to_owned()),
            ..Default::default()
        }),
        ..Default::default()
    };
    response.encode()
}

/// Checks the URL of the request at index 0: scheme, host, port and path, as
/// `CheckURLAndQueryParams` does for the parts that the service owns.
fn check_service_url(fixture: &Fixture) {
    let service_url = url_parse_s1::gurl(SERVICE_URL);
    let request_url = fixture.loader.url_at(0).expect("a request is pending");
    assert_eq!(service_url.scheme(), request_url.scheme());
    assert_eq!(service_url.host(), request_url.host());
    assert_eq!(service_url.port(), request_url.port());
    assert_eq!(service_url.path(), request_url.path());
}

/// Runs one request: checks the service's part of the request, answers it
/// with `response` and checks the callbacks.
fn answer_and_check(fixture: &mut Fixture, job: Job, payload: &[u8], response: &[u8]) {
    assert_eq!(fixture.loader.pending_count(), 1, "a request is pending");
    check_service_url(fixture);
    assert_eq!(
        fixture.loader.payload_at(0).as_deref(),
        Some(payload),
        "upload body of the request"
    );
    fixture.send_response_ok(200, response);
    assert_eq!(
        fixture.take_events(),
        vec![
            Event::ShouldJobRetry {
                response_code: 200,
                body: response.to_vec(),
            },
            Event::JobDone {
                status: DeviceManagementStatus::DmStatusSuccess,
                net_error: OK,
                body: response.to_vec(),
            },
        ]
    );
    drop(job);
}

#[test]
fn register_request() {
    let mut fixture = Fixture::new();
    let body = register_response();
    let job = fixture.start_registration_job(&body, RetryMethod::NoRetry);
    answer_and_check(&mut fixture, job, &body, &body);
}

#[test]
fn cert_based_register_request() {
    let mut fixture = Fixture::new();
    let body = register_response();
    let job = fixture.start_job(
        JobType::CertBasedRegistration,
        DMAuth::no_auth(),
        None,
        &body,
        RetryMethod::NoRetry,
        TimeDelta::ZERO,
    );
    answer_and_check(&mut fixture, job, &body, &body);
}

#[test]
fn browser_registration_request() {
    let mut fixture = Fixture::new();
    let body = register_response();
    let job = fixture.start_browser_registration_job(&body, RetryMethod::NoRetry, TimeDelta::ZERO);
    assert_eq!(
        fixture.loader.authorization_at(0).as_deref(),
        Some(format!("GoogleEnrollmentToken token={ENROLLMENT_TOKEN}").as_bytes())
    );
    answer_and_check(&mut fixture, job, &body, &body);
}

#[test]
fn policy_agent_registration_request() {
    let mut fixture = Fixture::new();
    let body = register_response();
    let job = fixture.start_job(
        JobType::PolicyAgentRegistration,
        DMAuth::from_enrollment_token(ENROLLMENT_TOKEN),
        None,
        &body,
        RetryMethod::NoRetry,
        TimeDelta::ZERO,
    );
    assert_eq!(
        fixture.loader.authorization_at(0).as_deref(),
        Some(format!("GoogleEnrollmentToken token={ENROLLMENT_TOKEN}").as_bytes())
    );
    answer_and_check(&mut fixture, job, &body, &body);
}

#[test]
fn renew_dm_token() {
    let mut fixture = Fixture::new();
    let response = renew_dm_token_response();
    let request = DeviceManagementRequest {
        renew_dm_token_request: Some(RenewDmTokenRequest::default()),
        ..Default::default()
    };
    let request_data = request.encode();
    let job = fixture.start_job(
        JobType::RenewDmToken,
        DMAuth::from_dm_token(DM_TOKEN),
        None,
        &request_data,
        RetryMethod::NoRetry,
        TimeDelta::ZERO,
    );
    assert_eq!(
        fixture.loader.authorization_at(0).as_deref(),
        Some(format!("GoogleDMToken token={DM_TOKEN}").as_bytes())
    );
    answer_and_check(&mut fixture, job, &request_data, &response);
}

#[test]
fn oidc_enrollment_request() {
    let mut fixture = Fixture::new();
    let body = register_response();
    let job = fixture.start_job(
        JobType::OidcRegistration,
        DMAuth::from_oidc_response(OIDC_ID_TOKEN),
        Some(OAUTH_TOKEN),
        &body,
        RetryMethod::NoRetry,
        TimeDelta::ZERO,
    );
    assert_eq!(
        fixture.loader.authorization_at(0).as_deref(),
        Some(
            format!("GoogleDM3PAuth oauth_token={OAUTH_TOKEN}, id_token={OIDC_ID_TOKEN}")
                .as_bytes()
        )
    );
    answer_and_check(&mut fixture, job, &body, &body);
}

#[test]
fn api_auth_code_fetch_request() {
    let mut fixture = Fixture::new();
    let body = api_access_response();
    let job = fixture.start_job(
        JobType::ApiAuthCodeFetch,
        DMAuth::no_auth(),
        Some(OAUTH_TOKEN),
        &body,
        RetryMethod::NoRetry,
        TimeDelta::ZERO,
    );
    answer_and_check(&mut fixture, job, &body, &body);
}
