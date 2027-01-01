// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/no_state_prefetch/common/no_state_prefetch_final_status.{h,cc}`.

/// `prerender::FinalStatus`: whether a prerender was used, or why it was cancelled.
///
/// The values are persisted to logs and must not be renumbered. Obsolete values
/// stay in the enum, as in the C++, so that every value has a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum FinalStatus {
    Used = 0,
    TimedOut = 1,
    /// Obsolete.
    Evicted = 2,
    /// Obsolete.
    ManagerShutdown = 3,
    /// Obsolete.
    Closed = 4,
    /// Obsolete.
    CreateNewWindow = 5,
    ProfileDestroyed = 6,
    AppTerminating = 7,
    /// Obsolete.
    JavascriptAlert = 8,
    AuthNeeded = 9,
    /// Obsolete.
    Https = 10,
    Download = 11,
    MemoryLimitExceeded = 12,
    /// Obsolete.
    JsOutOfMemory = 13,
    /// Obsolete.
    RendererUnresponsive = 14,
    TooManyProcesses = 15,
    RateLimitExceeded = 16,
    /// Obsolete.
    PendingSkipped = 17,
    /// Obsolete.
    ControlGroup = 18,
    /// Obsolete.
    Html5Media = 19,
    /// Obsolete.
    SourceRenderViewClosed = 20,
    RendererCrashed = 21,
    UnsupportedScheme = 22,
    /// Obsolete.
    InvalidHttpMethod = 23,
    /// Obsolete.
    WindowPrint = 24,
    RecentlyVisited = 25,
    /// Obsolete.
    WindowOpener = 26,
    /// Obsolete.
    PageIdConflict = 27,
    SafeBrowsing = 28,
    /// Obsolete.
    FragmentMismatch = 29,
    SslClientCertificateRequested = 30,
    CacheOrHistoryCleared = 31,
    Cancelled = 32,
    SslError = 33,
    /// Obsolete.
    CrossSiteNavigationPending = 34,
    /// Obsolete.
    DevtoolsAttached = 35,
    /// Obsolete.
    SessionStorageNamespaceMismatch = 36,
    /// Obsolete.
    NoUseGroup = 37,
    /// Obsolete.
    MatchCompleteDummy = 38,
    Duplicate = 39,
    OpenUrl = 40,
    /// Obsolete.
    WouldHaveBeenUsed = 41,
    /// Obsolete.
    RegisterProtocolHandler = 42,
    /// Obsolete.
    CreatingAudioStream = 43,
    /// Obsolete.
    PageBeingCaptured = 44,
    /// Obsolete.
    BadDeferredRedirect = 45,
    /// Obsolete.
    NavigationUncommitted = 46,
    /// Obsolete.
    NewNavigationEntry = 47,
    /// Obsolete.
    CookieStoreNotLoaded = 48,
    /// Obsolete.
    CookieConflict = 49,
    /// Obsolete.
    NonEmptyBrowsingInstance = 50,
    NavigationIntercepted = 51,
    /// Obsolete.
    PrerenderingDisabled = 52,
    /// Obsolete.
    CellularNetwork = 53,
    BlockThirdPartyCookies = 54,
    /// Obsolete.
    CredentialManagerApi = 55,
    NoStatePrefetchFinished = 56,
    LowEndDevice = 57,
    BrowserSwitch = 58,
    GwsHoldback = 59,
    Unknown = 60,
    NavigationPredictorHoldback = 61,
    SingleProcess = 62,
    /// Obsolete.
    LinkRelNextNotAllowed = 63,
    PrefetchHoldback = 64,
    /// The number of values. Not a status.
    Max = 65,
}

/// `NameFromFinalStatus`: a human-readable name for `final_status`.
pub const fn name_from_final_status(final_status: FinalStatus) -> &'static str {
    match final_status {
        FinalStatus::Used => "Used",
        FinalStatus::TimedOut => "Timed Out",
        FinalStatus::Evicted => "Evicted",
        FinalStatus::ManagerShutdown => "Manager Shutdown",
        FinalStatus::Closed => "Closed",
        FinalStatus::CreateNewWindow => "Create New Window",
        FinalStatus::ProfileDestroyed => "Profile Destroyed",
        FinalStatus::AppTerminating => "App Terminating",
        FinalStatus::JavascriptAlert => "Javascript Alert",
        FinalStatus::AuthNeeded => "Auth Needed",
        FinalStatus::Https => "HTTPS",
        FinalStatus::Download => "Download",
        FinalStatus::MemoryLimitExceeded => "Memory Limit Exceeded",
        FinalStatus::JsOutOfMemory => "JS Out Of Memory",
        FinalStatus::RendererUnresponsive => "Renderer Unresponsive",
        FinalStatus::TooManyProcesses => "Too many processes",
        FinalStatus::RateLimitExceeded => "Rate Limit Exceeded",
        FinalStatus::PendingSkipped => "Pending Skipped",
        FinalStatus::ControlGroup => "Control Group",
        FinalStatus::Html5Media => "HTML5 Media",
        FinalStatus::SourceRenderViewClosed => "Source Render View Closed",
        FinalStatus::RendererCrashed => "Renderer Crashed",
        FinalStatus::UnsupportedScheme => "Unsupported Scheme",
        FinalStatus::InvalidHttpMethod => "Invalid HTTP Method",
        FinalStatus::WindowPrint => "window.print",
        FinalStatus::RecentlyVisited => "Recently Visited",
        FinalStatus::WindowOpener => "window.opener",
        FinalStatus::PageIdConflict => "Page ID Conflict",
        FinalStatus::SafeBrowsing => "Safe Browsing",
        FinalStatus::FragmentMismatch => "Fragment Mismatch",
        FinalStatus::SslClientCertificateRequested => "SSL Client Certificate Requested",
        FinalStatus::CacheOrHistoryCleared => "Cache or History Cleared",
        FinalStatus::Cancelled => "Cancelled",
        FinalStatus::SslError => "SSL Error",
        FinalStatus::CrossSiteNavigationPending => "Cross-Site Navigation Pending",
        FinalStatus::DevtoolsAttached => "DevTools Attached To The Tab",
        FinalStatus::SessionStorageNamespaceMismatch => "Session Storage Namespace Mismatch",
        FinalStatus::NoUseGroup => "No Use Group",
        FinalStatus::MatchCompleteDummy => "Match Complete Dummy",
        FinalStatus::Duplicate => "Duplicate",
        FinalStatus::OpenUrl => "OpenURL",
        FinalStatus::WouldHaveBeenUsed => "WouldHaveBeenUsed",
        FinalStatus::RegisterProtocolHandler => "Register Protocol Handler",
        FinalStatus::CreatingAudioStream => "Creating Audio Stream",
        FinalStatus::PageBeingCaptured => "Page Being Captured",
        FinalStatus::BadDeferredRedirect => "Bad Deferred Redirect",
        FinalStatus::NavigationUncommitted => "Navigation Uncommitted",
        FinalStatus::NewNavigationEntry => "New Navigation Entry",
        FinalStatus::CookieStoreNotLoaded => "Cookie Store Not Loaded",
        FinalStatus::CookieConflict => "Cookie Conflict",
        FinalStatus::NonEmptyBrowsingInstance => "Non-Empty Browsing Instance",
        FinalStatus::NavigationIntercepted => "Navigation Intercepted",
        FinalStatus::PrerenderingDisabled => "Prerendering Disabled",
        FinalStatus::CellularNetwork => "Cellular Network",
        FinalStatus::BlockThirdPartyCookies => "Block Third Party Cookies",
        FinalStatus::CredentialManagerApi => "Credential Management API",
        FinalStatus::NoStatePrefetchFinished => "NoStatePrefetch Finished",
        FinalStatus::LowEndDevice => "Low-End Device",
        FinalStatus::BrowserSwitch => "BrowserSwitcher Switch",
        FinalStatus::GwsHoldback => "GWS Holdback",
        FinalStatus::Unknown => "Unknown",
        FinalStatus::NavigationPredictorHoldback => "Navigation Predictor Holdback",
        FinalStatus::SingleProcess => "Single Process Mode",
        FinalStatus::LinkRelNextNotAllowed => "Link Rel Next Not Allowed",
        FinalStatus::PrefetchHoldback => "NoStatePrefetch Holdback",
        FinalStatus::Max => "Max",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_histogram_enum() {
        assert_eq!(0, FinalStatus::Used as i32);
        assert_eq!(1, FinalStatus::TimedOut as i32);
        assert_eq!(6, FinalStatus::ProfileDestroyed as i32);
        assert_eq!(64, FinalStatus::PrefetchHoldback as i32);
        assert_eq!(65, FinalStatus::Max as i32);
    }

    #[test]
    fn names_of_used_and_max() {
        assert_eq!("Used", name_from_final_status(FinalStatus::Used));
        assert_eq!("Timed Out", name_from_final_status(FinalStatus::TimedOut));
        assert_eq!("Max", name_from_final_status(FinalStatus::Max));
    }

    #[test]
    fn names_of_obsolete_values_are_kept() {
        assert_eq!("Evicted", name_from_final_status(FinalStatus::Evicted));
        assert_eq!("HTTPS", name_from_final_status(FinalStatus::Https));
        assert_eq!(
            "Credential Management API",
            name_from_final_status(FinalStatus::CredentialManagerApi)
        );
    }

    #[test]
    fn names_of_current_values() {
        assert_eq!(
            "SSL Client Certificate Requested",
            name_from_final_status(FinalStatus::SslClientCertificateRequested)
        );
        assert_eq!(
            "Single Process Mode",
            name_from_final_status(FinalStatus::SingleProcess)
        );
        assert_eq!(
            "NoStatePrefetch Finished",
            name_from_final_status(FinalStatus::NoStatePrefetchFinished)
        );
    }
}
