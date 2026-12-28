// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/actor_login/internal/actor_login_metrics.{h,cc}`.
//!
//! The histograms are recorded in the [`Histograms`] that the caller passes,
//! where the C++ records them through `base::UmaHistogramEnumeration`.

use chromium_base::metrics::Histograms;
use components_password_manager_s2::browser::actor_login::actor_login_types::{
    ActorLoginError, CredentialsOrError, LoginStatusResult, LoginStatusResultOrError,
};

/// `actor_login::GetCredentialsResult`. Persisted to logs, so the values must
/// not change. Kept in sync with `ActorLoginGetCredentialsResult` in
/// `tools/metrics/histograms/metadata/password/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum GetCredentialsResult {
    ErrorUnknown = 0,
    Success = 1,
    ErrorServiceBusy = 2,
    ErrorInvalidTabInterface = 3,
    ErrorFillingNotAllowed = 4,
}

/// `actor_login::AttemptLoginResult`. Persisted to logs, so the values must not
/// change. Kept in sync with `ActorLoginAttemptLoginResult` in
/// `tools/metrics/histograms/metadata/password/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AttemptLoginResult {
    ErrorUnknown = 0,
    SuccessUsernameFilled = 1,
    SuccessPasswordFilled = 2,
    SuccessUsernameAndPasswordFilled = 3,
    ErrorNoSigninForm = 4,
    ErrorInvalidCredential = 5,
    ErrorNoFillableFields = 6,
    ErrorFillingNotAllowed = 7,
    ErrorServiceBusy = 8,
    ErrorInvalidTabInterface = 9,
    ErrorDeviceReauthRequired = 10,
    ErrorDeviceReauthFailed = 11,
    SuccessFederated = 12,
    ErrorFederatedContinuation = 13,
    ErrorFederatedAccountNotLoggedIn = 14,
    ErrorFederatedAccountIsSignUp = 15,
    ErrorFederatedAccountNotAvailable = 16,
    ErrorFederatedIdpReturnedError = 17,
    ErrorFederatedIdpNetworkError = 18,
    ErrorFederatedTokenRequestAborted = 19,
    ErrorFederatedFrameNotActive = 20,
    ErrorFederatedExpectedAccountNotPresent = 21,
    ErrorFederatedTimeout = 22,
    RequiresButtonClick = 23,
    ErrorPageChangedDuringFilling = 24,
}

/// `actor_login::ActorLoginAccountTypes`. Persisted to logs; kept in sync with
/// `ActorLoginAccountTypes` in `tools/metrics/histograms/metadata/actor/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ActorLoginAccountTypes {
    /// No credential picker was shown because there were no credentials saved.
    None = 0,
    Password = 1,
    Federated = 2,
    PasswordAndFederated = 3,
}

/// `actor_login::ActorLoginSelectedAccountType`. Persisted to logs; kept in
/// sync with `ActorLoginSelectedAccountType` in
/// `tools/metrics/histograms/metadata/actor/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ActorLoginSelectedAccountType {
    None = 0,
    Password = 1,
    Federated = 2,
}

/// `actor_login::ActorLoginFederatedLoginResult`. Persisted to logs; kept in
/// sync with `ActorLoginFederatedLoginResult` in
/// `tools/metrics/histograms/metadata/actor/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ActorLoginFederatedLoginResult {
    Success = 0,
    AccountNotLoggedIn = 2,
    AccountIsSignUp = 3,
    AccountNotAvailable = 4,
    IdpReturnedError = 5,
    IdpNetworkError = 6,
    TokenRequestAborted = 7,
    FrameNotActive = 8,
    ExpectedAccountNotPresent = 9,
    Timeout = 10,
    TimeoutByEmbedder = 11,
}

const GET_CREDENTIALS_RESULT_HISTOGRAM: &str = "PasswordManager.ActorLogin.GetCredentials.Result";
const ATTEMPT_LOGIN_RESULT_HISTOGRAM: &str = "PasswordManager.ActorLogin.AttemptLogin.Result";

fn record_get_credentials_enum(histograms: &Histograms, result: GetCredentialsResult) {
    histograms.record(GET_CREDENTIALS_RESULT_HISTOGRAM, result as i64);
}

fn record_attempt_login_enum(histograms: &Histograms, result: AttemptLoginResult) {
    histograms.record(ATTEMPT_LOGIN_RESULT_HISTOGRAM, result as i64);
}

/// `actor_login::RecordGetCredentialsResult(const CredentialsOrError&)`.
pub fn record_get_credentials_result(
    histograms: &Histograms,
    result_or_error: &CredentialsOrError,
) {
    let result = match result_or_error {
        Ok(_) => GetCredentialsResult::Success,
        Err(ActorLoginError::ServiceBusy) => GetCredentialsResult::ErrorServiceBusy,
        Err(ActorLoginError::InvalidTabInterface) => GetCredentialsResult::ErrorInvalidTabInterface,
        Err(ActorLoginError::FillingNotAllowed) => GetCredentialsResult::ErrorFillingNotAllowed,
        Err(ActorLoginError::FeatureDisabled) => GetCredentialsResult::ErrorUnknown,
    };
    record_get_credentials_enum(histograms, result);
}

/// `actor_login::RecordAttemptLoginResult(const LoginStatusResultOrError&)`.
pub fn record_attempt_login_result(
    histograms: &Histograms,
    result_or_error: &LoginStatusResultOrError,
) {
    let result = match result_or_error {
        Ok(status) => match status {
            LoginStatusResult::SuccessUsernameFilled => AttemptLoginResult::SuccessUsernameFilled,
            LoginStatusResult::SuccessPasswordFilled => AttemptLoginResult::SuccessPasswordFilled,
            LoginStatusResult::SuccessUsernameAndPasswordFilled => {
                AttemptLoginResult::SuccessUsernameAndPasswordFilled
            }
            LoginStatusResult::ErrorNoSigninForm => AttemptLoginResult::ErrorNoSigninForm,
            LoginStatusResult::ErrorInvalidCredential => AttemptLoginResult::ErrorInvalidCredential,
            LoginStatusResult::ErrorNoFillableFields => AttemptLoginResult::ErrorNoFillableFields,
            LoginStatusResult::ErrorDeviceReauthRequired => {
                AttemptLoginResult::ErrorDeviceReauthRequired
            }
            LoginStatusResult::ErrorDeviceReauthFailed => {
                AttemptLoginResult::ErrorDeviceReauthFailed
            }
            LoginStatusResult::SuccessFederated => AttemptLoginResult::SuccessFederated,
            LoginStatusResult::ErrorFederatedContinuation => {
                AttemptLoginResult::ErrorFederatedContinuation
            }
            LoginStatusResult::ErrorFederatedAccountNotLoggedIn => {
                AttemptLoginResult::ErrorFederatedAccountNotLoggedIn
            }
            LoginStatusResult::ErrorFederatedAccountIsSignUp => {
                AttemptLoginResult::ErrorFederatedAccountIsSignUp
            }
            LoginStatusResult::ErrorFederatedAccountNotAvailable => {
                AttemptLoginResult::ErrorFederatedAccountNotAvailable
            }
            LoginStatusResult::ErrorFederatedIdpReturnedError => {
                AttemptLoginResult::ErrorFederatedIdpReturnedError
            }
            LoginStatusResult::ErrorFederatedIdpNetworkError => {
                AttemptLoginResult::ErrorFederatedIdpNetworkError
            }
            LoginStatusResult::ErrorFederatedTokenRequestAborted => {
                AttemptLoginResult::ErrorFederatedTokenRequestAborted
            }
            LoginStatusResult::ErrorFederatedFrameNotActive => {
                AttemptLoginResult::ErrorFederatedFrameNotActive
            }
            LoginStatusResult::ErrorFederatedExpectedAccountNotPresent => {
                AttemptLoginResult::ErrorFederatedExpectedAccountNotPresent
            }
            LoginStatusResult::ErrorFederatedTimeout => AttemptLoginResult::ErrorFederatedTimeout,
            LoginStatusResult::RequiresButtonClick => AttemptLoginResult::RequiresButtonClick,
            LoginStatusResult::ErrorPageChangedDuringFilling => {
                AttemptLoginResult::ErrorPageChangedDuringFilling
            }
        },
        Err(ActorLoginError::ServiceBusy) => AttemptLoginResult::ErrorServiceBusy,
        Err(ActorLoginError::InvalidTabInterface) => AttemptLoginResult::ErrorInvalidTabInterface,
        Err(ActorLoginError::FillingNotAllowed) => AttemptLoginResult::ErrorFillingNotAllowed,
        Err(ActorLoginError::FeatureDisabled) => AttemptLoginResult::ErrorUnknown,
    };
    record_attempt_login_enum(histograms, result);
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_password_manager_s2::browser::actor_login::actor_login_types::Credential;

    #[test]
    fn get_credentials_result_histogram() {
        let histograms = Histograms::default();
        record_get_credentials_result(&histograms, &Ok(Vec::<Credential>::new()));
        record_get_credentials_result(&histograms, &Err(ActorLoginError::ServiceBusy));
        record_get_credentials_result(&histograms, &Err(ActorLoginError::FeatureDisabled));
        assert_eq!(
            histograms.samples(GET_CREDENTIALS_RESULT_HISTOGRAM),
            vec![
                GetCredentialsResult::Success as i64,
                GetCredentialsResult::ErrorServiceBusy as i64,
                GetCredentialsResult::ErrorUnknown as i64,
            ]
        );
    }

    #[test]
    fn attempt_login_result_histogram() {
        let histograms = Histograms::default();
        record_attempt_login_result(
            &histograms,
            &Ok(LoginStatusResult::SuccessUsernameAndPasswordFilled),
        );
        record_attempt_login_result(&histograms, &Err(ActorLoginError::FillingNotAllowed));
        assert_eq!(
            histograms.samples(ATTEMPT_LOGIN_RESULT_HISTOGRAM),
            vec![
                AttemptLoginResult::SuccessUsernameAndPasswordFilled as i64,
                AttemptLoginResult::ErrorFillingNotAllowed as i64,
            ]
        );
    }
}
