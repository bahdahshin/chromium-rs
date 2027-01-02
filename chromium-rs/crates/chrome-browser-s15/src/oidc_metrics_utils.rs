// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/enterprise/signin/oidc_metrics_utils.{h,cc}`.
//!
//! `base::UmaHistogramTimes` records milliseconds. The latency functions
//! record `TimeDelta::in_millis()` in the same way.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

const OIDC_ENROLLMENT_HISTOGRAM_NAME: &str = "Enterprise.OidcEnrollment";
const OIDC_INTERCEPTION_SUFFIX: &str = ".Interception";
const OIDC_PROFILE_CREATION_SUFFIX: &str = ".ProfileCreation";
const OIDC_FUNNEL_SUFFIX: &str = ".Funnel";
const OIDC_RESULT_SUFFIX: &str = ".Result";

/// `OidcInterceptionFunnelStep`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OidcInterceptionFunnelStep {
    ValidRedirectionCaptured = 0,
    SuccessfulInfoParsed = 1,
    EnrollmentStarted = 2,
    ConsetDialogShown = 3,
    ProfileRegistrationStarted = 4,
}

impl OidcInterceptionFunnelStep {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: Self = Self::ProfileRegistrationStarted;
}

/// `OidcProfileCreationFunnelStep`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OidcProfileCreationFunnelStep {
    ProfileCreated = 0,
    PolicyFetchStarted = 1,
    AddingPrimaryAccount = 2,
}

impl OidcProfileCreationFunnelStep {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: Self = Self::AddingPrimaryAccount;
}

/// `OidcInterceptionResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OidcInterceptionResult {
    InterceptionInProgress = 0,
    NoInterceptForCurrentProfile = 1,
    InvalidUrlOrTokens = 2,
    ConsetDialogRejected = 3,
    FailedToRegisterProfile = 4,
    InvalidProfile = 5,
    RegistrationTimeout = 6,
    BrowserSigninDisabled = 7,
}

impl OidcInterceptionResult {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: Self = Self::BrowserSigninDisabled;
}

/// `OidcProfileCreationResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OidcProfileCreationResult {
    EnrollmentSucceeded = 0,
    SwitchedToExistingProfile = 1,
    FailedToCreateProfile = 2,
    FailedToFetchPolicy = 3,
    FailedToAddPrimaryAccount = 4,
    MismatchingProfileId = 5,
}

impl OidcProfileCreationResult {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: Self = Self::MismatchingProfileId;
}

/// `GetIdentityTypeSuffix`.
fn identity_type_suffix(is_dasher_based: bool) -> &'static str {
    if is_dasher_based {
        ".Dasher-based"
    } else {
        ".Dasherless"
    }
}

/// `GetSuccessSuffix`.
fn success_suffix(success: bool) -> &'static str {
    if success {
        ".Success"
    } else {
        ".Failure"
    }
}

/// `RecordOidcInterceptionFunnelStep`.
pub fn record_oidc_interception_funnel_step(
    histograms: &Histograms,
    step: OidcInterceptionFunnelStep,
) {
    let name =
        format!("{OIDC_ENROLLMENT_HISTOGRAM_NAME}{OIDC_INTERCEPTION_SUFFIX}{OIDC_FUNNEL_SUFFIX}");
    histograms.record(&name, step as i64);
}

/// `RecordOidcInterceptionResult`.
pub fn record_oidc_interception_result(histograms: &Histograms, result: OidcInterceptionResult) {
    let name =
        format!("{OIDC_ENROLLMENT_HISTOGRAM_NAME}{OIDC_INTERCEPTION_SUFFIX}{OIDC_RESULT_SUFFIX}");
    histograms.record(&name, result as i64);
}

/// `RecordOidcProfileCreationFunnelStep`.
pub fn record_oidc_profile_creation_funnel_step(
    histograms: &Histograms,
    step: OidcProfileCreationFunnelStep,
    is_dasher_based: bool,
) {
    let name = format!(
        "{OIDC_ENROLLMENT_HISTOGRAM_NAME}{OIDC_PROFILE_CREATION_SUFFIX}{OIDC_FUNNEL_SUFFIX}{}",
        identity_type_suffix(is_dasher_based)
    );
    histograms.record(&name, step as i64);
}

/// `RecordOidcProfileCreationResult`.
pub fn record_oidc_profile_creation_result(
    histograms: &Histograms,
    result: OidcProfileCreationResult,
    is_dasher_based: bool,
) {
    let name = format!(
        "{OIDC_ENROLLMENT_HISTOGRAM_NAME}{OIDC_PROFILE_CREATION_SUFFIX}{OIDC_RESULT_SUFFIX}{}",
        identity_type_suffix(is_dasher_based)
    );
    histograms.record(&name, result as i64);
}

/// `RecordOidcEnrollmentRegistrationLatency`. `None` leaves out the identity
/// type, as the C++ `std::nullopt` does.
pub fn record_oidc_enrollment_registration_latency(
    histograms: &Histograms,
    is_dasher_based: Option<bool>,
    success: bool,
    latency: TimeDelta,
) {
    let identity = is_dasher_based.map_or("", identity_type_suffix);
    let name = format!(
        "{OIDC_ENROLLMENT_HISTOGRAM_NAME}{identity}.RegistrationLatency{}",
        success_suffix(success)
    );
    histograms.record(&name, latency.in_millis());
}

/// `RecordOidcEnrollmentPolicyFetchLatency`.
pub fn record_oidc_enrollment_policy_fetch_latency(
    histograms: &Histograms,
    is_dasher_based: bool,
    success: bool,
    latency: TimeDelta,
) {
    let name = format!(
        "{OIDC_ENROLLMENT_HISTOGRAM_NAME}{}.PolicyFetchLatency{}",
        identity_type_suffix(is_dasher_based),
        success_suffix(success)
    );
    histograms.record(&name, latency.in_millis());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn funnel_and_result_names() {
        let histograms = Histograms::default();
        record_oidc_interception_funnel_step(
            &histograms,
            OidcInterceptionFunnelStep::EnrollmentStarted,
        );
        record_oidc_interception_result(&histograms, OidcInterceptionResult::BrowserSigninDisabled);
        record_oidc_profile_creation_funnel_step(
            &histograms,
            OidcProfileCreationFunnelStep::AddingPrimaryAccount,
            false,
        );
        record_oidc_profile_creation_result(
            &histograms,
            OidcProfileCreationResult::MismatchingProfileId,
            true,
        );
        assert_eq!(
            histograms.samples("Enterprise.OidcEnrollment.Interception.Funnel"),
            vec![2]
        );
        assert_eq!(
            histograms.samples("Enterprise.OidcEnrollment.Interception.Result"),
            vec![7]
        );
        assert_eq!(
            histograms.samples("Enterprise.OidcEnrollment.ProfileCreation.Funnel.Dasherless"),
            vec![2]
        );
        assert_eq!(
            histograms.samples("Enterprise.OidcEnrollment.ProfileCreation.Result.Dasher-based"),
            vec![5]
        );
    }

    #[test]
    fn latency_names_and_units() {
        let histograms = Histograms::default();
        record_oidc_enrollment_registration_latency(
            &histograms,
            None,
            true,
            TimeDelta::from_millis(1500),
        );
        record_oidc_enrollment_registration_latency(
            &histograms,
            Some(true),
            false,
            TimeDelta::from_millis(20),
        );
        record_oidc_enrollment_policy_fetch_latency(
            &histograms,
            false,
            true,
            TimeDelta::from_millis(30),
        );
        assert_eq!(
            histograms.samples("Enterprise.OidcEnrollment.RegistrationLatency.Success"),
            vec![1500]
        );
        assert_eq!(
            histograms
                .samples("Enterprise.OidcEnrollment.Dasher-based.RegistrationLatency.Failure"),
            vec![20]
        );
        assert_eq!(
            histograms.samples("Enterprise.OidcEnrollment.Dasherless.PolicyFetchLatency.Success"),
            vec![30]
        );
    }
}
