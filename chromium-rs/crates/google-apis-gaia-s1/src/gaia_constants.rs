// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `google_apis/gaia/gaia_constants.h`: the Google Authentication service
//! constants. The C++ namespace `GaiaConstants` is this module, and the `k`
//! prefix of each name is dropped, so `GaiaConstants::kChromeSource` is
//! [`CHROME_SOURCE`].

/// Gaia source for accounting, used on ChromeOS.
pub const CHROME_OS_SOURCE: &str = "chromeos";
/// Gaia source for accounting, used by the browser.
pub const CHROME_SOURCE: &str = "ChromiumBrowser";

/// Used as Gaia source suffix to detect retry requests because of
/// `GoogleServiceAuthError::UNEXPECTED_SERVICE_RESPONSE`.
pub const UNEXPECTED_SERVICE_RESPONSE: &str = "UnexpectedServiceResponse";

// OAuth2 scopes. Keep the list of OAuth2 scopes sorted alphabetically.

/// OAuth2 scope for access to Account Capabilities API.
pub const ACCOUNT_CAPABILITIES_OAUTH2_SCOPE: &str =
    "https://www.googleapis.com/auth/account.capabilities";
/// OAuth2 scope for access to all Google APIs.
pub const ANY_API_OAUTH2_SCOPE: &str = "https://www.googleapis.com/auth/any-api";
/// OAuth2 scope for access to Chrome sync APIs.
pub const CHROME_SYNC_OAUTH2_SCOPE: &str = "https://www.googleapis.com/auth/chromesync";
/// OAuth2 scope for access to Chrome sync preview APIs.
pub const CHROME_SYNC_PREVIEW_OAUTH2_SCOPE: &str =
    "https://www.googleapis.com/auth/chromesync.preview";
/// OAuth2 scope for access to clear cut logs.
pub const CLEAR_CUT_OAUTH2_SCOPE: &str = "https://www.googleapis.com/auth/cclog";
/// Service/scope names for device management (cloud-based policy) server.
pub const DEVICE_MANAGEMENT_SERVICE_OAUTH: &str =
    "https://www.googleapis.com/auth/chromeosdevicemanagement";
/// OAuth2 scope for access to Drive.
pub const DRIVE_OAUTH2_SCOPE: &str = "https://www.googleapis.com/auth/drive";
/// OAuth2 scope for FCM, the Firebase Cloud Messaging service.
pub const FCM_OAUTH_SCOPE: &str = "https://www.googleapis.com/auth/firebase.messaging";
/// OAuth2 scope for access to Google account information (email).
pub const GOOGLE_USER_INFO_EMAIL: &str = "https://www.googleapis.com/auth/userinfo.email";
/// OAuth2 scope for access to Google account information (profile).
pub const GOOGLE_USER_INFO_PROFILE: &str = "https://www.googleapis.com/auth/userinfo.profile";
/// OAuth2 scope for Lens.
pub const LENS_OAUTH2_SCOPE: &str = "https://www.googleapis.com/auth/lens";
/// OAuth1 login scope.
pub const OAUTH1_LOGIN_SCOPE: &str = "https://www.google.com/accounts/OAuthLogin";
/// OAuth2 scope for search results.
pub const SEARCH_RESULTS_OAUTH2_SCOPE: &str = "https://www.googleapis.com/auth/searchresults";
/// OAuth2 scope for access to the SecureConnect API.
pub const SECURE_CONNECT_OAUTH2_SCOPE: &str = "https://www.googleapis.com/auth/bce.secureconnect";
/// OAuth2 scope for access to the Secure Gateway API.
pub const SECURE_GATEWAY_OAUTH2_SCOPE: &str =
    "https://www.googleapis.com/auth/cloud-secure-gateway-users.access";
/// OAuth2 scope for support content API.
pub const SUPPORT_CONTENT_OAUTH2_SCOPE: &str = "https://www.googleapis.com/auth/supportcontent";

/// Key of the canonical email of the account to sign in, in the ClientOAuth
/// request.
pub const CLIENT_OAUTH_EMAIL_KEY: &str = "email";
/// Refresh token that is guaranteed to be invalid.
pub const INVALID_REFRESH_TOKEN: &str = "invalid_refresh_token";
/// Name of the Google authentication cookie.
pub const GAIA_SIGNIN_COOKIE_NAME: &str = "SAPISID";

/// Sentinel of the Chrome Refresh Token Binding assertion.
pub const TOKEN_BINDING_ASSERTION_SENTINEL: &str = "DBSC_CHALLENGE_IF_REQUIRED";
/// Placeholder of a token binding assertion that failed to be signed.
pub const TOKEN_BINDING_ASSERTION_FAILED_PLACEHOLDER: &str = "SIGNATURE_FAILED";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_have_the_chromium_values() {
        assert_eq!(CHROME_OS_SOURCE, "chromeos");
        assert_eq!(CHROME_SOURCE, "ChromiumBrowser");
    }

    #[test]
    fn token_binding_sentinels_have_the_chromium_values() {
        assert_eq!(
            TOKEN_BINDING_ASSERTION_SENTINEL,
            "DBSC_CHALLENGE_IF_REQUIRED"
        );
        assert_eq!(
            TOKEN_BINDING_ASSERTION_FAILED_PLACEHOLDER,
            "SIGNATURE_FAILED"
        );
    }
}
