// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/preloading.h`.

use std::cmp::Ordering;

/// `content::PreloadingType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PreloadingType {
    /// No PreloadingType is present.
    Unspecified = 0,
    /// Establishes a connection (including potential TLS handshake) with an
    /// origin.
    Preconnect = 2,
    /// Fetches the main frame HTML before the user starts navigating.
    Prefetch = 3,
    /// Preloads and renders a page before the user navigates to it.
    Prerender = 4,
    /// Fetches resources in advance, without running JavaScript or rendering.
    NoStatePrefetch = 5,
    /// Fetches resources in advance, without running JavaScript. It replaces
    /// `NoStatePrefetch`.
    PrerenderUntilScript = 7,
}

/// `content::PreloadingPredictor`: a predictor that triggers preloading. Two
/// predictors are equal when their UKM values are equal, and the order is
/// reversed on the UKM value, as in C++.
#[derive(Clone, Copy, Debug)]
pub struct PreloadingPredictor {
    ukm_value: i64,
    name: &'static str,
}

impl PreloadingPredictor {
    /// `PreloadingPredictor(int64_t ukm_value, std::string_view name)`.
    pub const fn new(ukm_value: i64, name: &'static str) -> Self {
        PreloadingPredictor { ukm_value, name }
    }

    /// `ukm_value()`.
    pub const fn ukm_value(&self) -> i64 {
        self.ukm_value
    }

    /// `name()`.
    pub const fn name(&self) -> &'static str {
        self.name
    }
}

impl PartialEq for PreloadingPredictor {
    /// `operator==`. The name is not compared, since each predictor has a
    /// distinct UKM value.
    fn eq(&self, other: &Self) -> bool {
        other.ukm_value == self.ukm_value
    }
}

impl Eq for PreloadingPredictor {}

impl PartialOrd for PreloadingPredictor {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PreloadingPredictor {
    /// `operator<=>`: `other.ukm_value_ <=> ukm_value_`, which is reversed.
    fn cmp(&self, other: &Self) -> Ordering {
        other.ukm_value.cmp(&self.ukm_value)
    }
}

/// The predictors of `content::preloading_predictor`.
pub mod preloading_predictor {
    use super::PreloadingPredictor;

    pub const UNSPECIFIED: PreloadingPredictor = PreloadingPredictor::new(0, "Unspecified");
    pub const URL_POINTER_DOWN_ON_ANCHOR: PreloadingPredictor =
        PreloadingPredictor::new(1, "UrlPointerDownOnAnchor");
    pub const URL_POINTER_HOVER_ON_ANCHOR: PreloadingPredictor =
        PreloadingPredictor::new(2, "UrlPointerHoverOnAnchor");
    pub const LINK_REL: PreloadingPredictor = PreloadingPredictor::new(3, "LinkRel");
    pub const BACK_GESTURE_NAVIGATION: PreloadingPredictor =
        PreloadingPredictor::new(4, "BackGestureNavigation");
    pub const MODERATE_VIEWPORT_HEURISTIC: PreloadingPredictor =
        PreloadingPredictor::new(6, "ViewportHeuristic");
    pub const EAGER_VIEWPORT_HEURISTIC: PreloadingPredictor =
        PreloadingPredictor::new(7, "EagerViewportHeuristic");
}

/// `content::PreloadingEligibility`. Values 50 to 99 are reserved for the
/// values of `PrefetchStatus`, and values 100 to 199 for embedders.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PreloadingEligibility {
    /// Not defined for a particular preloading trigger prediction.
    Unspecified = 0,
    /// Eligible and triggered for a preloading predictor.
    Eligible = 1,
    /// Preloading was disabled.
    PreloadingDisabled = 2,
    /// Triggered from the background or a hidden page.
    Hidden = 3,
    /// Cross origin navigation while preloading was restricted to same-origin.
    CrossOrigin = 4,
    /// Low memory restrictions.
    LowMemory = 5,
    /// Running JavaScript was disabled for the URL.
    JavascriptDisabled = 6,
    /// The Data Saver setting was enabled.
    DataSaverEnabled = 7,
    /// Triggered from a page that has an effective url.
    HasEffectiveUrl = 8,
    /// Only a single renderer process is allowed.
    SingleProcess = 9,
    // 10 is obsolete: link-rel:next URLs.
    /// The page has third party cookies.
    ThirdPartyCookies = 11,
    /// Called before the time limit to invoke one more preloading operation.
    PreloadingInvokedWithinTimelimit = 12,
    /// The renderer processes limit was exceeded.
    RendererProcessLimitExceeded = 13,
    /// The Battery Saver setting was enabled.
    BatterySaverEnabled = 14,
    /// Not supported for WebContents.
    PreloadingUnsupportedByWebContents = 15,
    /// Triggered under memory pressure.
    MemoryPressure = 16,
    /// A DevTools client temporarily disabled preloading.
    PreloadingDisabledByDevTools = 17,
    /// Some triggers only allow https.
    HttpsOnly = 18,
    /// Ineligible for non-http(s).
    HttpOrHttpsOnly = 19,
    /// The network is too slow.
    SlowNetwork = 20,
    // 21 was the V8 optimizer, now removed.
    /// The initial URL is controlled by a ServiceWorker and then redirected.
    RedirectFromServiceWorker = 22,
    /// The initial URL is redirected to a URL controlled by a ServiceWorker.
    RedirectToServiceWorker = 23,
    /// A registered service worker has no fetch handler.
    UserHasServiceWorkerNoFetchHandler = 24,
    /// The URL is not allowed by the connection allowlist.
    BlockedByConnectionAllowlist = 25,
    UserHasCookies = 55,
    UserHasServiceWorker = 56,
    /// Similar to `HttpsOnly`, kept for the metrics values.
    SchemeIsNotHttps = 57,
    NonDefaultStoragePartition = 59,
    RetryAfter = 77,
    PrefetchProxyNotAvailable = 78,
    HostIsNonUnique = 86,
    ExistingProxy = 88,
    // 89 is obsolete: BrowserContext off the record.
    SameSiteCrossOriginPrefetchRequiredProxy = 96,
    /// The end of the values reserved for embedders.
    PreloadingEligibilityContentEnd = 100,
    /// The start of the values reserved for `PrerenderBackNavigationEligibility`.
    PreloadingEligibilityContentStart2 = 200,
    /// The end of that range.
    PreloadingEligibilityContentEnd2 = 250,
}

/// `content::PreloadingHoldbackStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PreloadingHoldbackStatus {
    /// Not set yet. Only when the attempt was not eligible.
    Unspecified = 0,
    /// Eligible and not disabled by a holdback.
    Allowed = 1,
    /// Eligible but disabled by a field trial holdback.
    Holdback = 2,
}

/// `content::PreloadingTriggeringOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PreloadingTriggeringOutcome {
    /// Not triggered, or a holdback.
    Unspecified = 0,
    /// Wanted to trigger, but an equivalent attempt was in progress.
    Duplicate = 2,
    /// Triggered and did not fail, but did not complete in time.
    Running = 3,
    /// Triggered and ready to be used for the next navigation.
    Ready = 4,
    /// Triggered, completed, and used for the next navigation.
    Success = 5,
    /// Triggered but encountered an error and failed.
    Failure = 6,
    /// Triggered, but the outcome is not known.
    TriggeredButOutcomeUnknown = 7,
    /// Completed and upgraded to Prerender.
    TriggeredButUpgradedToPrerender = 8,
    /// Triggered but pending for starting its initial navigation.
    TriggeredButPending = 9,
    /// Used for triggers that do not perform a preloading operation.
    NoOp = 10,
}

/// `PreloadingTriggeringOutcome::kMaxValue`.
pub const PRELOADING_TRIGGERING_OUTCOME_MAX_VALUE: PreloadingTriggeringOutcome =
    PreloadingTriggeringOutcome::NoOp;

/// `content::PreloadingFailureReason`. Values from 100 to 999 are reserved for
/// `content`, and from 1000 on for the embedder. The meaning of the values
/// beyond 100 depends on the preloading type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PreloadingFailureReason {
    /// Not a failure.
    Unspecified = 0,
    /// The start of the values that preloading types can add.
    PreloadingFailureReasonCommonEnd = 100,
    /// The start of the values that the embedder can add.
    PreloadingFailureReasonContentEnd = 1000,
}

/// `content::UrlMatchType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UrlMatchType {
    Exact,
    NoVarySearch,
    UrlPredicateMatch,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predictors_compare_by_ukm_value_in_reverse() {
        let anchor = preloading_predictor::URL_POINTER_DOWN_ON_ANCHOR;
        let link = preloading_predictor::LINK_REL;
        assert_eq!(anchor.name(), "UrlPointerDownOnAnchor");
        assert!(anchor != link);
        // The C++ operator<=> compares the other UKM value first, so the
        // predictor with the smaller UKM value is the greater one.
        assert!(anchor > link);
        assert_eq!(link.ukm_value(), 3);
    }

    #[test]
    fn preloading_values_match_cpp() {
        assert_eq!(PreloadingType::PrerenderUntilScript as i32, 7);
        assert_eq!(PreloadingEligibility::Eligible as i32, 1);
        assert_eq!(PRELOADING_TRIGGERING_OUTCOME_MAX_VALUE as i32, 10);
        assert_eq!(
            PreloadingFailureReason::PreloadingFailureReasonContentEnd as i32,
            1000
        );
    }
}
