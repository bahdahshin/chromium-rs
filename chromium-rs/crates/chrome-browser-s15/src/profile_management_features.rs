// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/enterprise/profile_management/profile_management_features.{h,cc}`.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `kEnableProfileTokenManagement`.
pub static ENABLE_PROFILE_TOKEN_MANAGEMENT: Feature = Feature {
    name: "EnableProfileTokenManagement",
    enabled_by_default: false,
};

/// `kOidcAuthProfileManagement`.
pub static OIDC_AUTH_PROFILE_MANAGEMENT: Feature = Feature {
    name: "OidcAuthProfileManagement",
    enabled_by_default: true,
};

/// `kOidcAuthResponseInterception`.
pub static OIDC_AUTH_RESPONSE_INTERCEPTION: Feature = Feature {
    name: "OidcAuthResponseInterception",
    enabled_by_default: true,
};

/// `kOidcEnrollmentTimeout`. The C++ gives this feature its name explicitly,
/// so the name keeps the `k`.
pub static OIDC_ENROLLMENT_TIMEOUT: Feature = Feature {
    name: "kOidcEnrollmentTimeout",
    enabled_by_default: true,
};

/// `kOidcEnrollmentAuthSource`.
pub static OIDC_ENROLLMENT_AUTH_SOURCE: Feature = Feature {
    name: "OidcEnrollmentAuthSource",
    enabled_by_default: false,
};

/// `kOidcAuthHeaderInterception`.
pub static OIDC_AUTH_HEADER_INTERCEPTION: Feature = Feature {
    name: "OidcAuthHeaderInterception",
    enabled_by_default: true,
};

/// `kOidcAuthStubDmToken`.
pub static OIDC_AUTH_STUB_DM_TOKEN: FeatureParam<&'static str> = FeatureParam {
    feature: &OIDC_AUTH_PROFILE_MANAGEMENT,
    name: "dm_token",
    default: "",
};

/// `kOidcAuthStubProfileId`.
pub static OIDC_AUTH_STUB_PROFILE_ID: FeatureParam<&'static str> = FeatureParam {
    feature: &OIDC_AUTH_PROFILE_MANAGEMENT,
    name: "profile_id",
    default: "",
};

/// `kOidcAuthStubClientId`.
pub static OIDC_AUTH_STUB_CLIENT_ID: FeatureParam<&'static str> = FeatureParam {
    feature: &OIDC_AUTH_PROFILE_MANAGEMENT,
    name: "client_id",
    default: "",
};

/// `kOidcAuthStubUserName`.
pub static OIDC_AUTH_STUB_USER_NAME: FeatureParam<&'static str> = FeatureParam {
    feature: &OIDC_AUTH_PROFILE_MANAGEMENT,
    name: "user_name",
    default: "",
};

/// `kOidcAuthStubUserEmail`.
pub static OIDC_AUTH_STUB_USER_EMAIL: FeatureParam<&'static str> = FeatureParam {
    feature: &OIDC_AUTH_PROFILE_MANAGEMENT,
    name: "user_email",
    default: "",
};

/// `kOidcAuthIsDasherBased`.
pub static OIDC_AUTH_IS_DASHER_BASED: FeatureParam<bool> = FeatureParam {
    feature: &OIDC_AUTH_PROFILE_MANAGEMENT,
    name: "is_dasher_based",
    default: true,
};

/// `kOidcAuthForceErrorUi`. The value is a `SigninChoiceErrorType`, and 0
/// means no error.
pub static OIDC_AUTH_FORCE_ERROR_UI: FeatureParam<i32> = FeatureParam {
    feature: &OIDC_AUTH_PROFILE_MANAGEMENT,
    name: "force_error_ui",
    default: 0,
};

/// `kOidcAuthForceTimeoutUi`.
pub static OIDC_AUTH_FORCE_TIMEOUT_UI: FeatureParam<bool> = FeatureParam {
    feature: &OIDC_AUTH_PROFILE_MANAGEMENT,
    name: "force_timeout_ui",
    default: false,
};

/// `kOidcEnrollRegistrationTimeout`.
pub static OIDC_ENROLL_REGISTRATION_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &OIDC_ENROLLMENT_TIMEOUT,
    name: "registration_timeout",
    default: TimeDelta::from_secs(30),
};

/// `kOidcAuthAdditionalHosts`: a comma-separated list of hosts.
pub static OIDC_AUTH_ADDITIONAL_HOSTS: FeatureParam<&'static str> = FeatureParam {
    feature: &OIDC_ENROLLMENT_AUTH_SOURCE,
    name: "hosts",
    default: "",
};

/// `kOidcAuthAdditionalUrls`: a comma-separated list of URLs.
pub static OIDC_AUTH_ADDITIONAL_URLS: FeatureParam<&'static str> = FeatureParam {
    feature: &OIDC_AUTH_HEADER_INTERCEPTION,
    name: "urls",
    default: "",
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn feature_defaults() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&ENABLE_PROFILE_TOKEN_MANAGEMENT));
        assert!(features.is_enabled(&OIDC_AUTH_PROFILE_MANAGEMENT));
        assert!(features.is_enabled(&OIDC_AUTH_RESPONSE_INTERCEPTION));
        assert!(features.is_enabled(&OIDC_ENROLLMENT_TIMEOUT));
        assert!(!features.is_enabled(&OIDC_ENROLLMENT_AUTH_SOURCE));
        assert!(features.is_enabled(&OIDC_AUTH_HEADER_INTERCEPTION));
    }

    #[test]
    fn param_defaults() {
        let features = FeatureList::default();
        assert_eq!(OIDC_AUTH_STUB_DM_TOKEN.get_string(&features), "");
        assert!(OIDC_AUTH_IS_DASHER_BASED.get(&features));
        assert_eq!(OIDC_AUTH_FORCE_ERROR_UI.get(&features), 0);
        assert!(!OIDC_AUTH_FORCE_TIMEOUT_UI.get(&features));
        assert_eq!(
            OIDC_ENROLL_REGISTRATION_TIMEOUT.get(&features),
            TimeDelta::from_secs(30)
        );
        assert_eq!(OIDC_AUTH_ADDITIONAL_HOSTS.get_string(&features), "");
        assert_eq!(OIDC_AUTH_ADDITIONAL_URLS.get_string(&features), "");
    }

    #[test]
    fn timeout_param_uses_the_explicit_feature_name() {
        let mut features = FeatureList::default();
        features.set_param(&OIDC_ENROLLMENT_TIMEOUT, "registration_timeout", "5s");
        assert_eq!(
            OIDC_ENROLL_REGISTRATION_TIMEOUT.get(&features),
            TimeDelta::from_secs(5)
        );
    }
}
