// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/preloading/prerender/prerender_final_status.h` and
//! `.cc`.
//!
//! The final status of a prerender. The values are persisted in logs and
//! histograms, so they must not change. The values of the entries that are no
//! longer used are not listed here, as in the C++.

use content_public_s1::preloading::PreloadingFailureReason;

/// `content::PrerenderFinalStatus`.
#[allow(clippy::upper_case_acronyms)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum PrerenderFinalStatus {
    Activated = 0,
    Destroyed = 1,
    LowEndDevice = 2,
    InvalidSchemeRedirect = 5,
    InvalidSchemeNavigation = 6,
    NavigationRequestBlockedByCsp = 9,
    MojoBinderPolicy = 11,
    RendererProcessCrashed = 13,
    RendererProcessKilled = 14,
    Download = 15,
    TriggerDestroyed = 16,
    NavigationNotCommitted = 17,
    NavigationBadHttpStatus = 18,
    ClientCertRequested = 19,
    NavigationRequestNetworkError = 20,
    CancelAllHostsForTesting = 22,
    DidFailLoad = 23,
    Stop = 24,
    SslCertificateError = 25,
    LoginAuthRequested = 26,
    UaChangeRequiresReload = 27,
    BlockedByClient = 28,
    MixedContent = 30,
    TriggerBackgrounded = 31,
    MemoryLimitExceeded = 36,
    DataSaverEnabled = 38,
    TriggerUrlHasEffectiveUrl = 39,
    ActivatedBeforeStarted = 40,
    InactivePageRestriction = 41,
    StartFailed = 42,
    TimeoutBackgrounded = 43,
    CrossSiteRedirectInInitialNavigation = 44,
    CrossSiteNavigationInInitialNavigation = 45,
    SameSiteCrossOriginRedirectNotOptInInInitialNavigation = 48,
    SameSiteCrossOriginNavigationNotOptInInInitialNavigation = 49,
    ActivationNavigationParameterMismatch = 50,
    ActivatedInBackground = 51,
    ActivationNavigationDestroyedBeforeSuccess = 53,
    TabClosedByUserGesture = 54,
    TabClosedWithoutUserGesture = 55,
    PrimaryMainFrameRendererProcessCrashed = 56,
    PrimaryMainFrameRendererProcessKilled = 57,
    ActivationFramePolicyNotCompatible = 58,
    PreloadingDisabled = 59,
    BatterySaverEnabled = 60,
    ActivatedDuringMainFrameNavigation = 61,
    PreloadingUnsupportedByWebContents = 62,
    CrossSiteRedirectInMainFrameNavigation = 63,
    CrossSiteNavigationInMainFrameNavigation = 64,
    SameSiteCrossOriginRedirectNotOptInInMainFrameNavigation = 65,
    SameSiteCrossOriginNavigationNotOptInInMainFrameNavigation = 66,
    MemoryPressureOnTrigger = 67,
    MemoryPressureAfterTriggered = 68,
    PrerenderingDisabledByDevTools = 69,
    SpeculationRuleRemoved = 71,
    ActivatedWithAuxiliaryBrowsingContexts = 72,
    MaxNumOfRunningImmediatePrerendersExceeded = 73,
    MaxNumOfRunningNonImmediatePrerendersExceeded = 74,
    MaxNumOfRunningEmbedderPrerendersExceeded = 75,
    PrerenderingUrlHasEffectiveUrl = 76,
    RedirectedPrerenderingUrlHasEffectiveUrl = 77,
    ActivationUrlHasEffectiveUrl = 78,
    JavaScriptInterfaceAdded = 79,
    JavaScriptInterfaceRemoved = 80,
    AllPrerenderingCanceled = 81,
    WindowClosed = 82,
    OtherPrerenderedPageActivated = 84,
    PrerenderFailedDuringPrefetch = 86,
    BrowsingDataRemoved = 87,
    PrerenderHostReused = 88,
    FormSubmitWhenPrerendering = 89,
    CrossDocumentRestart = 90,
    PrefetchFailedCrossOriginSubframe = 91,
    UnexpectedMainFrameNavigation = 92,
    AudioOutput = 93,
}
impl PrerenderFinalStatus {
    /// `PrerenderFinalStatus::kMaxValue`.
    pub const MAX_VALUE: Self = Self::AudioOutput;
}

/// The reason that `ToPreloadingFailureReason` converts to: the status plus
/// `PreloadingFailureReasonCommonEnd`, as an integer. The C++ enum takes any
/// integer, and [`PreloadingFailureReason`] of `content-public-s1` lists only
/// its named values, so the value is returned as the integer itself.
pub fn to_preloading_failure_reason(status: PrerenderFinalStatus) -> i32 {
    status as i32 + PreloadingFailureReason::PreloadingFailureReasonCommonEnd as i32
}

// static_assert: the largest status still fits below the embedder's values.
const _: () = assert!(
    (PrerenderFinalStatus::MAX_VALUE as i32)
        + (PreloadingFailureReason::PreloadingFailureReasonCommonEnd as i32)
        < (PreloadingFailureReason::PreloadingFailureReasonContentEnd as i32)
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_values_are_offset_into_the_failure_reasons() {
        assert_eq!(
            to_preloading_failure_reason(PrerenderFinalStatus::Activated),
            100
        );
        assert_eq!(
            to_preloading_failure_reason(PrerenderFinalStatus::Destroyed),
            101
        );
        assert_eq!(PrerenderFinalStatus::MAX_VALUE as i32, 93);
        assert_eq!(
            to_preloading_failure_reason(PrerenderFinalStatus::MAX_VALUE),
            193
        );
    }
}
