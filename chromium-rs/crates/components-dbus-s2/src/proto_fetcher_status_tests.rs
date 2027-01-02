// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/supervised_user/core/browser/proto_fetcher_status_unittest.cc`.

use google_apis_gaia_s1::google_service_auth_error::{
    GoogleServiceAuthError, InvalidGaiaCredentialsReason, State as AuthState,
};
use net_base_s2::net_error_list::{ERR_FAILED, ERR_IO_PENDING};
use net_http_s1::http_status_code::HttpStatusCode;

use crate::proto_fetcher_status::{ProtoFetcherStatus, State};

#[test]
fn create_ok_status() {
    let ok_status = ProtoFetcherStatus::ok();
    assert!(ok_status.is_ok());
    assert!(!ok_status.is_transient_error());
    assert!(!ok_status.is_persistent_error());
    assert_eq!(ok_status.state(), State::Ok);
    assert_eq!(ok_status.http_status_or_net_error().value(), 0);
}

#[test]
fn create_auth_error_status_with_transient_error() {
    let error_status = ProtoFetcherStatus::from_google_service_auth_error(
        GoogleServiceAuthError::from_connection_error(ERR_FAILED),
    );
    assert!(!error_status.is_ok());
    assert!(error_status.is_transient_error());
    assert!(!error_status.is_persistent_error());
    assert_eq!(error_status.state(), State::GoogleServiceAuthError);
    assert_eq!(error_status.http_status_or_net_error().value(), 0);
    assert_eq!(
        error_status.google_service_auth_error().state(),
        AuthState::ConnectionFailed
    );
}

#[test]
fn create_auth_error_status_with_persistent_error() {
    let error_status = ProtoFetcherStatus::from_google_service_auth_error(
        GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
            InvalidGaiaCredentialsReason::Unknown,
        ),
    );
    assert!(!error_status.is_ok());
    assert!(!error_status.is_transient_error());
    assert!(error_status.is_persistent_error());
    assert_eq!(error_status.state(), State::GoogleServiceAuthError);
    assert_eq!(error_status.http_status_or_net_error().value(), 0);
    assert_eq!(
        error_status.google_service_auth_error().state(),
        AuthState::InvalidGaiaCredentials
    );
}

#[test]
fn create_http_status_or_net_error() {
    let error_status = ProtoFetcherStatus::from_http_status_or_net_error(ERR_IO_PENDING);
    assert!(!error_status.is_ok());
    assert!(error_status.is_transient_error());
    assert!(!error_status.is_persistent_error());
    assert_eq!(error_status.state(), State::HttpStatusOrNetError);
    assert_eq!(
        error_status.http_status_or_net_error().value(),
        ERR_IO_PENDING
    );
}

#[test]
fn create_http_auth_error() {
    let error_status =
        ProtoFetcherStatus::from_http_status_or_net_error(HttpStatusCode::HTTP_UNAUTHORIZED.0);
    assert!(!error_status.is_ok());
    assert!(!error_status.is_transient_error());
    assert!(error_status.is_persistent_error());
    assert_eq!(error_status.state(), State::HttpStatusOrNetError);
    assert_eq!(
        error_status.http_status_or_net_error().value(),
        HttpStatusCode::HTTP_UNAUTHORIZED.0
    );
}

#[test]
fn create_invalid_response() {
    let error_status = ProtoFetcherStatus::invalid_response();
    assert!(!error_status.is_ok());
    assert!(!error_status.is_transient_error());
    assert!(error_status.is_persistent_error());
    assert_eq!(error_status.state(), State::InvalidResponse);
    assert_eq!(error_status.http_status_or_net_error().value(), 0);
}
