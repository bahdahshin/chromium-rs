// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/identity_manager/access_token_restriction.h`
//! and `.cc`: the Google OAuth2 scopes, and the consumers that may use them
//! without the user being signed in.
//!
//! The feature state is read from the [`FeatureList`] that the caller passes.
//! The C++ code reads the global `base::FeatureList`.
//!
//! The C++ code depends on `BUILDFLAG(ENABLE_PDF_SAVE_TO_DRIVE)`, which comes
//! from a build file that is not in the source tree. The port assumes it is on,
//! as in a branded Linux desktop build, and sets [`ENABLE_PDF_SAVE_TO_DRIVE`].
//! The C++ `IS_ANDROID` branches are not compiled for Linux and are not ported.

use chromium_base::feature::FeatureList;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s3::signin_switches::{
    ENABLE_ACCOUNT_PREVIEW_DATA, RESTRICT_DEVICE_MANAGEMENT_SERVICE_OAUTH_SCOPE,
};
use google_apis_gaia_s1::gaia_constants::{
    ANY_API_OAUTH2_SCOPE, CHROME_SYNC_OAUTH2_SCOPE, CHROME_SYNC_PREVIEW_OAUTH2_SCOPE,
    DEVICE_MANAGEMENT_SERVICE_OAUTH, DRIVE_OAUTH2_SCOPE, GOOGLE_USER_INFO_EMAIL,
    GOOGLE_USER_INFO_PROFILE, SECURE_CONNECT_OAUTH2_SCOPE,
};

/// `BUILDFLAG(ENABLE_PDF_SAVE_TO_DRIVE)`. See the module documentation.
pub const ENABLE_PDF_SAVE_TO_DRIVE: bool = true;

/// `signin::OAuth2ScopeRestriction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OAuth2ScopeRestriction {
    /// The scope can be used with no restriction.
    NoRestriction,
    /// The scope can be used when the user is signed in to Chrome.
    SignedIn,
    /// The scope can only be used by a OAuth2 privileged consumer.
    PrivilegedOAuth2Consumer,
}

/// `IsUnrestrictedOAuth2Scopes`: whether `scope` is a Google OAuth2 API scope
/// that does not require the user to be signed in to the browser.
fn is_unrestricted_oauth2_scopes(features: &FeatureList, scope: &str) -> bool {
    if scope == CHROME_SYNC_PREVIEW_OAUTH2_SCOPE {
        return features.is_enabled(&ENABLE_ACCOUNT_PREVIEW_DATA);
    }

    // Check kill switch for Device Management Service OAuth scope. This is not
    // Android, so the check is compiled.
    if scope == DEVICE_MANAGEMENT_SERVICE_OAUTH {
        return !features.is_enabled(&RESTRICT_DEVICE_MANAGEMENT_SERVICE_OAUTH_SCOPE);
    }

    // Not Fuchsia, so the Drive scope is listed when PDF save to Drive is on.
    let is_drive_scope = ENABLE_PDF_SAVE_TO_DRIVE && scope == DRIVE_OAUTH2_SCOPE;
    matches!(
        scope,
        GOOGLE_USER_INFO_EMAIL | GOOGLE_USER_INFO_PROFILE | SECURE_CONNECT_OAUTH2_SCOPE
    ) || is_drive_scope
}

/// `IsPrivilegedOAuth2Scopes`: whether `scope` needs a privileged consumer.
fn is_privileged_oauth2_scopes(scope: &str) -> bool {
    ANY_API_OAUTH2_SCOPE == scope
}

/// `signin::GetOAuth2ScopeRestriction`.
pub fn get_oauth2_scope_restriction(features: &FeatureList, scope: &str) -> OAuth2ScopeRestriction {
    if is_unrestricted_oauth2_scopes(features, scope) {
        return OAuth2ScopeRestriction::NoRestriction;
    }

    if is_privileged_oauth2_scopes(scope) {
        return OAuth2ScopeRestriction::PrivilegedOAuth2Consumer;
    }

    // By default, OAuth2 access token requires the user to be signed in.
    OAuth2ScopeRestriction::SignedIn
}

/// `signin::IsPrivilegedOAuth2Consumer`: whether the consumer has privileged
/// access to all Google API scopes, regardless of the user consent level.
pub fn is_privileged_oauth2_consumer(oauth_consumer_id: OAuthConsumerId) -> bool {
    oauth_consumer_id == OAuthConsumerId::ExtensionsIdentityAPI
}

/// `signin::IsConsumerAllowlistedForScope`: whether the consumer and scope pair
/// is allowlisted to bypass the default restrictions, such as the required
/// sign-in level.
pub fn is_consumer_allowlisted_for_scope(oauth_consumer_id: OAuthConsumerId, scope: &str) -> bool {
    matches!(
        (oauth_consumer_id, scope),
        (
            OAuthConsumerId::TabContextContainersService,
            CHROME_SYNC_OAUTH2_SCOPE
        ) | (
            OAuthConsumerId::SyncDeviceStatisticsMetrics,
            CHROME_SYNC_OAUTH2_SCOPE
        ) | (
            OAuthConsumerId::UserCloudManagementStatusFetcher,
            DEVICE_MANAGEMENT_SERVICE_OAUTH
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use google_apis_gaia_s1::gaia_constants::OAUTH1_LOGIN_SCOPE;

    /// The cases of `AccessTokenRestrictionParamTest`, with the default feature
    /// state.
    fn test_params() -> Vec<(&'static str, OAuth2ScopeRestriction)> {
        use OAuth2ScopeRestriction::{NoRestriction, PrivilegedOAuth2Consumer, SignedIn};
        let mut params = vec![
            (ANY_API_OAUTH2_SCOPE, PrivilegedOAuth2Consumer),
            (GOOGLE_USER_INFO_EMAIL, NoRestriction),
            (GOOGLE_USER_INFO_PROFILE, NoRestriction),
            (OAUTH1_LOGIN_SCOPE, SignedIn),
            (SECURE_CONNECT_OAUTH2_SCOPE, NoRestriction),
            (DEVICE_MANAGEMENT_SERVICE_OAUTH, SignedIn),
        ];
        if ENABLE_PDF_SAVE_TO_DRIVE {
            params.push((DRIVE_OAUTH2_SCOPE, NoRestriction));
        }
        params
    }

    #[test]
    fn verify_scope() {
        let features = FeatureList::default();
        for (scope, restriction) in test_params() {
            assert_eq!(
                get_oauth2_scope_restriction(&features, scope),
                restriction,
                "scope {scope}"
            );
        }
    }

    #[test]
    fn privileged_oauth2_consumer() {
        assert!(is_privileged_oauth2_consumer(
            OAuthConsumerId::ExtensionsIdentityAPI
        ));
        assert!(!is_privileged_oauth2_consumer(
            OAuthConsumerId::SyncDeviceStatisticsMetrics
        ));
        assert!(!is_privileged_oauth2_consumer(
            OAuthConsumerId::OptimizationGuideGetHints
        ));
    }

    #[test]
    fn consumer_allowlisted_for_scope() {
        assert!(is_consumer_allowlisted_for_scope(
            OAuthConsumerId::TabContextContainersService,
            CHROME_SYNC_OAUTH2_SCOPE
        ));
        assert!(is_consumer_allowlisted_for_scope(
            OAuthConsumerId::SyncDeviceStatisticsMetrics,
            CHROME_SYNC_OAUTH2_SCOPE
        ));
        assert!(is_consumer_allowlisted_for_scope(
            OAuthConsumerId::UserCloudManagementStatusFetcher,
            DEVICE_MANAGEMENT_SERVICE_OAUTH
        ));

        // Same consumer, different scope.
        assert!(!is_consumer_allowlisted_for_scope(
            OAuthConsumerId::SyncDeviceStatisticsMetrics,
            GOOGLE_USER_INFO_EMAIL
        ));
        assert!(!is_consumer_allowlisted_for_scope(
            OAuthConsumerId::UserCloudManagementStatusFetcher,
            OAUTH1_LOGIN_SCOPE
        ));

        // Different consumer, same scope.
        assert!(!is_consumer_allowlisted_for_scope(
            OAuthConsumerId::OptimizationGuideGetHints,
            CHROME_SYNC_OAUTH2_SCOPE
        ));
        assert!(!is_consumer_allowlisted_for_scope(
            OAuthConsumerId::CloudPolicyClientRegistration,
            DEVICE_MANAGEMENT_SERVICE_OAUTH
        ));
    }

    #[test]
    fn chrome_sync_preview_unrestricted_when_feature_enabled() {
        let mut features = FeatureList::default();
        features.set_enabled(&ENABLE_ACCOUNT_PREVIEW_DATA, true);
        assert_eq!(
            get_oauth2_scope_restriction(&features, CHROME_SYNC_PREVIEW_OAUTH2_SCOPE),
            OAuth2ScopeRestriction::NoRestriction
        );
    }

    #[test]
    fn chrome_sync_preview_restricted_when_feature_disabled() {
        let mut features = FeatureList::default();
        features.set_enabled(&ENABLE_ACCOUNT_PREVIEW_DATA, false);
        assert_eq!(
            get_oauth2_scope_restriction(&features, CHROME_SYNC_PREVIEW_OAUTH2_SCOPE),
            OAuth2ScopeRestriction::SignedIn
        );
    }
}
