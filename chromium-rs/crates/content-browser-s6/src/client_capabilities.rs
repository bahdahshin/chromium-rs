// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of content/browser/webauth/client_capabilities.h.

/// Client capabilities of the WebAuthn specification, as strings.
///
/// These are the subset of client capabilities computed by the browser.
/// See <https://w3c.github.io/webauthn/#enumdef-clientcapability>.
pub const CONDITIONAL_CREATE: &str = "conditionalCreate";
pub const CONDITIONAL_GET: &str = "conditionalGet";
pub const CONDITIONAL_PASSIVE_GET: &str = "conditionalPassiveGet";
pub const HYBRID_TRANSPORT: &str = "hybridTransport";
pub const PASSKEY_PLATFORM_AUTHENTICATOR: &str = "passkeyPlatformAuthenticator";
pub const USER_VERIFYING_PLATFORM_AUTHENTICATOR: &str = "userVerifyingPlatformAuthenticator";
pub const RELATED_ORIGINS: &str = "relatedOrigins";
pub const IMMEDIATE_GET: &str = "immediateGet";
pub const SIGNAL_ALL_ACCEPTED_CREDENTIALS: &str = "signalAllAcceptedCredentials";
pub const SIGNAL_CURRENT_USER_DETAILS: &str = "signalCurrentUserDetails";
pub const SIGNAL_UNKNOWN_CREDENTIAL: &str = "signalUnknownCredential";

/// All capabilities always reported by the browser. Feature-gated
/// capabilities such as `CONDITIONAL_PASSIVE_GET` are excluded.
pub const ALL: [&str; 10] = [
    CONDITIONAL_CREATE,
    CONDITIONAL_GET,
    HYBRID_TRANSPORT,
    IMMEDIATE_GET,
    PASSKEY_PLATFORM_AUTHENTICATOR,
    RELATED_ORIGINS,
    SIGNAL_ALL_ACCEPTED_CREDENTIALS,
    SIGNAL_CURRENT_USER_DETAILS,
    SIGNAL_UNKNOWN_CREDENTIAL,
    USER_VERIFYING_PLATFORM_AUTHENTICATOR,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_has_the_cpp_entries_and_excludes_feature_gated() {
        assert_eq!(ALL.len(), 10);
        assert_eq!(ALL[0], "conditionalCreate");
        assert_eq!(ALL[9], "userVerifyingPlatformAuthenticator");
        assert!(!ALL.contains(&CONDITIONAL_PASSIVE_GET));
    }
}
