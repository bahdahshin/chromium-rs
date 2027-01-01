// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/service/metrics/glic_structured_metrics_conversions.{h,cc}`.
//!
//! The C++ code converts to the enums of the generated structured metrics
//! events (`metrics::structured::events::v2::glic`). Those are generated at build
//! time, so this file has its own enums with the same values, in the same order.
//! The build flag STRUCTURED_METRICS_ENABLED is taken as on.

use chrome_browser_s5::glic_enums::{BlockedGoogleDomain, ClientLoadErrorReason};

/// `GlicClientLoadErrorReason` of the structured metrics events.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlicClientLoadErrorReason {
    Unknown,
    Unavailable,
    IneligibleAccount,
    LocationMismatch,
    DisabledByAdmin,
    Offline,
    SignIn,
    CookieSyncFailed,
    GuestLoadFailed,
    GuestProcessGone,
    ClientError,
    ClientLoadTimeout,
    WarmedTimeout,
    GuestOriginBlocked,
    GuestApiNotAllowed,
    PendingProviderChange,
    GuestHttpClientError,
    GuestHttpServerError,
    GuestProcessCrashed,
    GuestProcessKilled,
    GuestProcessOom,
    GuestProcessLaunchFailed,
    GuestProcessIntegrityFailure,
    ClientLoadTimeoutNavigationInProgress,
    ClientLoadTimeoutNavigationNotCommitted,
    ClientLoadTimeoutBeforeOnload,
    ClientLoadTimeoutAfterOnload,
    ProviderSwitchNotice,
    GuestOriginBlockedGuestOrigin,
    GuestOriginBlockedNonHttp,
    GuestOriginBlockedGoogleDomain,
    GuestErrorPage,
    AssistantChoicePrompt,
}

/// `GlicBlockedGoogleDomain` of the structured metrics events.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlicBlockedGoogleDomain {
    Other,
    Accounts,
    ConsentOrDataSharing,
    AccountOrBilling,
    SupportOrPolicies,
    GeminiEnterpriseHost,
    WorkforceAuthPortal,
    GoogleSearchOrSorry,
    CloudOrWorkspace,
}

/// `ToStructuredClientLoadErrorReason`.
pub fn to_structured_client_load_error_reason(
    reason: ClientLoadErrorReason,
) -> GlicClientLoadErrorReason {
    use ClientLoadErrorReason as R;
    use GlicClientLoadErrorReason as Out;
    match reason {
        R::Unknown => Out::Unknown,
        R::Unavailable => Out::Unavailable,
        R::IneligibleAccount => Out::IneligibleAccount,
        R::LocationMismatch => Out::LocationMismatch,
        R::DisabledByAdmin => Out::DisabledByAdmin,
        R::Offline => Out::Offline,
        R::SignIn => Out::SignIn,
        R::CookieSyncFailed => Out::CookieSyncFailed,
        R::GuestLoadFailed => Out::GuestLoadFailed,
        R::GuestProcessGone => Out::GuestProcessGone,
        R::ClientError => Out::ClientError,
        R::ClientLoadTimeout => Out::ClientLoadTimeout,
        R::WarmedTimeout => Out::WarmedTimeout,
        R::GuestOriginBlocked => Out::GuestOriginBlocked,
        R::GuestApiNotAllowed => Out::GuestApiNotAllowed,
        R::PendingProviderChange => Out::PendingProviderChange,
        R::GuestHttpClientError => Out::GuestHttpClientError,
        R::GuestHttpServerError => Out::GuestHttpServerError,
        R::GuestProcessCrashed => Out::GuestProcessCrashed,
        R::GuestProcessKilled => Out::GuestProcessKilled,
        R::GuestProcessOom => Out::GuestProcessOom,
        R::GuestProcessLaunchFailed => Out::GuestProcessLaunchFailed,
        R::GuestProcessIntegrityFailure => Out::GuestProcessIntegrityFailure,
        R::ClientLoadTimeoutNavigationInProgress => Out::ClientLoadTimeoutNavigationInProgress,
        R::ClientLoadTimeoutNavigationNotCommitted => Out::ClientLoadTimeoutNavigationNotCommitted,
        R::ClientLoadTimeoutBeforeOnload => Out::ClientLoadTimeoutBeforeOnload,
        R::ClientLoadTimeoutAfterOnload => Out::ClientLoadTimeoutAfterOnload,
        R::ProviderSwitchNotice => Out::ProviderSwitchNotice,
        R::GuestOriginBlockedGuestOrigin => Out::GuestOriginBlockedGuestOrigin,
        R::GuestOriginBlockedNonHttp => Out::GuestOriginBlockedNonHttp,
        R::GuestOriginBlockedGoogleDomain => Out::GuestOriginBlockedGoogleDomain,
        R::GuestErrorPage => Out::GuestErrorPage,
        R::AssistantChoicePrompt => Out::AssistantChoicePrompt,
    }
}

/// `ToStructuredBlockedGoogleDomain`.
pub fn to_structured_blocked_google_domain(domain: BlockedGoogleDomain) -> GlicBlockedGoogleDomain {
    use BlockedGoogleDomain as D;
    match domain {
        D::Other => GlicBlockedGoogleDomain::Other,
        D::Accounts => GlicBlockedGoogleDomain::Accounts,
        D::ConsentOrDataSharing => GlicBlockedGoogleDomain::ConsentOrDataSharing,
        D::AccountOrBilling => GlicBlockedGoogleDomain::AccountOrBilling,
        D::SupportOrPolicies => GlicBlockedGoogleDomain::SupportOrPolicies,
        D::GeminiEnterpriseHost => GlicBlockedGoogleDomain::GeminiEnterpriseHost,
        D::WorkforceAuthPortal => GlicBlockedGoogleDomain::WorkforceAuthPortal,
        D::GoogleSearchOrSorry => GlicBlockedGoogleDomain::GoogleSearchOrSorry,
        D::CloudOrWorkspace => GlicBlockedGoogleDomain::CloudOrWorkspace,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_the_first_and_last_reasons() {
        assert_eq!(
            to_structured_client_load_error_reason(ClientLoadErrorReason::Unknown),
            GlicClientLoadErrorReason::Unknown
        );
        assert_eq!(
            to_structured_client_load_error_reason(ClientLoadErrorReason::AssistantChoicePrompt),
            GlicClientLoadErrorReason::AssistantChoicePrompt
        );
        assert_eq!(
            to_structured_client_load_error_reason(
                ClientLoadErrorReason::GuestOriginBlockedGoogleDomain
            ),
            GlicClientLoadErrorReason::GuestOriginBlockedGoogleDomain
        );
    }

    #[test]
    fn maps_every_blocked_domain() {
        assert_eq!(
            to_structured_blocked_google_domain(BlockedGoogleDomain::Other),
            GlicBlockedGoogleDomain::Other
        );
        assert_eq!(
            to_structured_blocked_google_domain(BlockedGoogleDomain::CloudOrWorkspace),
            GlicBlockedGoogleDomain::CloudOrWorkspace
        );
    }
}
