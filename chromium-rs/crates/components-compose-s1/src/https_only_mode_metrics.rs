// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/security_interstitials/core/https_only_mode_metrics.{h,cc}`.
//!
//! The histograms go to a [`Histograms`] that the caller passes in.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

/// The main histogram that records events about HTTPS-First Mode and HTTPS
/// Upgrades.
pub const EVENT_HISTOGRAM: &str = "Security.HttpsFirstMode.NavigationEvent";
/// Same as [`EVENT_HISTOGRAM`], but only recorded if the event happened on a
/// navigation where HFM was enabled due to the site engagement heuristic.
pub const EVENT_HISTOGRAM_WITH_ENGAGEMENT_HEURISTIC: &str =
    "Security.HttpsFirstModeWithEngagementHeuristic.NavigationEvent";
/// Same as [`EVENT_HISTOGRAM`], but only recorded if the event happened on a
/// navigation where HFM was enabled due to the HFM-ESB pairing.
pub const EVENT_HISTOGRAM_WITH_ESB_PAIRING: &str =
    "Security.HttpsFirstModeWithEsbPairing.NavigationEvent";
pub const NAVIGATION_REQUEST_SECURITY_LEVEL_HISTOGRAM: &str =
    "Security.NavigationRequestSecurityLevel";
/// Histogram that records enabled/disabled states for sites.
pub const SITE_ENGAGEMENT_HEURISTIC_STATE_HISTOGRAM: &str =
    "Security.HttpsFirstModeWithEngagementHeuristic.State";
/// Histogram that records the current number of host that have HFM enabled due
/// to the site engagement heuristic.
pub const SITE_ENGAGEMENT_HEURISTIC_HOST_COUNT_HISTOGRAM: &str =
    "Security.HttpsFirstModeWithEngagementHeuristic.HostCount";
/// Histogram that records the accumulated number of host that have HFM enabled
/// at some point due to the site engagement heuristic.
pub const SITE_ENGAGEMENT_HEURISTIC_ACCUMULATED_HOST_COUNT_HISTOGRAM: &str =
    "Security.HttpsFirstModeWithEngagementHeuristic.AccumulatedHostCount";
/// Histogram that records the duration a host has HFM enabled due to the site
/// engagement heuristic.
pub const SITE_ENGAGEMENT_HEURISTIC_ENFORCEMENT_DURATION_HISTOGRAM: &str =
    "Security.HttpsFirstModeWithEngagementHeuristic.Duration";
/// Histogram that records why HTTPS-First Mode interstitial was shown.
pub const INTERSTITIAL_REASON_HISTOGRAM: &str = "Security.HttpsFirstMode.InterstitialReason";

/// Converts a count, as the C++ `int` histogram sample does: the low 32 bits are kept.
fn int_sample(count: usize) -> i64 {
    i64::from((count as u32) as i32)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    UpgradeAttempted = 0,
    UpgradeSucceeded = 1,
    UpgradeFailed = 2,
    UpgradeCertError = 3,
    UpgradeNetError = 4,
    UpgradeTimedOut = 5,
    PrerenderCancelled = 6,
    UpgradeNotAttempted = 7,
    UpgradeRedirectLoop = 8,
    TypedSchemelessUpgradeAttempted = 9,
    TypedSchemelessUpgradeSucceeded = 10,
    TypedSchemelessUpgradeTimedOut = 11,
}

impl Event {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::TypedSchemelessUpgradeTimedOut;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NavigationRequestSecurityLevel {
    Unknown = 0,
    Secure = 1,
    Insecure = 2,
    HstsUpgraded = 3,
    Localhost = 4,
    Upgraded = 5,
    OtherScheme = 6,
    Allowlisted = 7,
    NonUniqueHostname = 8,
    ExplicitHttpScheme = 9,
    CaptivePortalLogin = 10,
    SingleLabelHostname = 11,
    NonDefaultPorts = 12,
    HttpsEnforcedOnHostname = 13,
    TypedSchemelessUpgraded = 14,
}

impl NavigationRequestSecurityLevel {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::TypedSchemelessUpgraded;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SiteEngagementHeuristicState {
    Enabled = 0,
    Disabled = 1,
}

impl SiteEngagementHeuristicState {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Disabled;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InterstitialReason {
    Unknown = 0,
    Pref = 1,
    AdvancedProtection = 2,
    SiteEngagementHeuristic = 3,
    TypicallySecureUserHeuristic = 4,
    Incognito = 5,
    Balanced = 6,
    EsbPairing = 7,
    IsolatedMode = 8,
}

impl InterstitialReason {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::IsolatedMode;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FallbackReason {
    None = 0,
    TimerFired = 1,
    CertError = 2,
    RedirectLoop = 3,
    NetError = 4,
}

impl FallbackReason {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NetError;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockingResult {
    Unknown = 0,
    InsecureRequest = 1,
    InsecureRequestPermitted = 2,
    InsecureRequestAllowlisted = 3,
    InterstitialProceed = 4,
    InterstitialDontProceed = 5,
}

impl BlockingResult {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::InterstitialDontProceed;
}

/// `HttpInterstitialState`: why HTTPS-First Mode applies to a navigation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HttpInterstitialState {
    /// Whether HTTPS-First Mode is enabled using the global UI toggle.
    pub enabled_by_pref: bool,
    /// Whether HTTPS-First Mode is enabled because the navigation is in Incognito
    /// (when HFM-in-Incognito is enabled).
    pub enabled_by_incognito: bool,
    /// Whether HTTPS-First Mode is enabled because the navigation is in
    /// Enterprise Isolated Mode (when HFM-in-Incognito is enabled).
    pub enabled_by_isolated_mode: bool,
    /// Whether HTTPS-First Mode is enabled for the current site due to the
    /// site engagement heuristic.
    pub enabled_by_engagement_heuristic: bool,
    /// Whether HTTPS-First Mode is enabled because the user is in the Advanced
    /// Protection program.
    pub enabled_by_advanced_protection: bool,
    /// Whether HTTPS-First Mode is enabled because the user's browsing pattern
    /// is typically secure, i.e. they mainly visit HTTPS sites.
    pub enabled_by_typically_secure_browsing: bool,
    /// Whether HTTPS-First Mode is enabled in a balanced mode, which attempts to
    /// warn when HTTPS can be expected to succeed, but not when it will likely
    /// fail (e.g. to non-unique hostnames).
    pub enabled_in_balanced_mode: bool,
    /// Whether HTTPS-First Mode is enabled because the user has Enhanced Safe
    /// Browsing enabled and has not manually customized their HFM settings.
    pub enabled_by_esb_pairing: bool,
}

/// `RecordHttpsFirstModeNavigation`.
pub fn record_https_first_mode_navigation(
    histograms: &Histograms,
    event: Event,
    interstitial_state: &HttpInterstitialState,
) {
    histograms.record(EVENT_HISTOGRAM, event as i64);
    if !interstitial_state.enabled_by_pref
        && !interstitial_state.enabled_in_balanced_mode
        && interstitial_state.enabled_by_engagement_heuristic
    {
        // Only record the engagement heuristic histogram if HTTPS-First Mode wasn't
        // enabled by the UI setting.
        histograms.record(EVENT_HISTOGRAM_WITH_ENGAGEMENT_HEURISTIC, event as i64);
    }
    if interstitial_state.enabled_by_esb_pairing {
        histograms.record(EVENT_HISTOGRAM_WITH_ESB_PAIRING, event as i64);
    }
}

/// `RecordNavigationRequestSecurityLevel`.
pub fn record_navigation_request_security_level(
    histograms: &Histograms,
    level: NavigationRequestSecurityLevel,
) {
    histograms.record(NAVIGATION_REQUEST_SECURITY_LEVEL_HISTOGRAM, level as i64);
}

/// `RecordSiteEngagementHeuristicState`.
pub fn record_site_engagement_heuristic_state(
    histograms: &Histograms,
    state: SiteEngagementHeuristicState,
) {
    histograms.record(SITE_ENGAGEMENT_HEURISTIC_STATE_HISTOGRAM, state as i64);
}

/// `RecordSiteEngagementHeuristicCurrentHostCounts`. The C++ histogram samples
/// are `int`, so a count is converted with the C++ rule: its low 32 bits are kept.
pub fn record_site_engagement_heuristic_current_host_counts(
    histograms: &Histograms,
    current_count: usize,
    accumulated_count: usize,
) {
    histograms.record(
        SITE_ENGAGEMENT_HEURISTIC_HOST_COUNT_HISTOGRAM,
        int_sample(current_count),
    );
    histograms.record(
        SITE_ENGAGEMENT_HEURISTIC_ACCUMULATED_HOST_COUNT_HISTOGRAM,
        int_sample(accumulated_count),
    );
}

/// `RecordSiteEngagementHeuristicEnforcementDuration`.
pub fn record_site_engagement_heuristic_enforcement_duration(
    histograms: &Histograms,
    enforcement_duration: TimeDelta,
) {
    histograms.record(
        SITE_ENGAGEMENT_HEURISTIC_ENFORCEMENT_DURATION_HISTOGRAM,
        enforcement_duration.in_millis(),
    );
}

/// `GetInterstitialReason`. Several flags can be set; the first one of this
/// list wins.
pub fn get_interstitial_reason(interstitial_state: &HttpInterstitialState) -> InterstitialReason {
    // Advanced Protection locks the HTTPS-First Mode UI setting, so it has a
    // higher priority than the other reasons. The lowest priority is given to
    // HFM-in-Incognito.
    if interstitial_state.enabled_by_advanced_protection {
        return InterstitialReason::AdvancedProtection;
    }
    if interstitial_state.enabled_by_engagement_heuristic {
        return InterstitialReason::SiteEngagementHeuristic;
    }
    if interstitial_state.enabled_by_typically_secure_browsing {
        return InterstitialReason::TypicallySecureUserHeuristic;
    }
    if interstitial_state.enabled_by_pref {
        return InterstitialReason::Pref;
    }
    if interstitial_state.enabled_by_esb_pairing {
        return InterstitialReason::EsbPairing;
    }
    if interstitial_state.enabled_in_balanced_mode {
        return InterstitialReason::Balanced;
    }
    if interstitial_state.enabled_by_incognito {
        return InterstitialReason::Incognito;
    }
    if interstitial_state.enabled_by_isolated_mode {
        return InterstitialReason::IsolatedMode;
    }
    InterstitialReason::Unknown
}

/// `RecordInterstitialReason`.
pub fn record_interstitial_reason(
    histograms: &Histograms,
    interstitial_state: &HttpInterstitialState,
) {
    histograms.record(
        INTERSTITIAL_REASON_HISTOGRAM,
        get_interstitial_reason(interstitial_state) as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_with(f: impl FnOnce(&mut HttpInterstitialState)) -> HttpInterstitialState {
        let mut state = HttpInterstitialState::default();
        f(&mut state);
        state
    }

    #[test]
    fn histogram_names() {
        assert_eq!("Security.HttpsFirstMode.NavigationEvent", EVENT_HISTOGRAM);
        assert_eq!(
            "Security.HttpsFirstModeWithEsbPairing.NavigationEvent",
            EVENT_HISTOGRAM_WITH_ESB_PAIRING
        );
        assert_eq!(
            "Security.HttpsFirstModeWithEngagementHeuristic.Duration",
            SITE_ENGAGEMENT_HEURISTIC_ENFORCEMENT_DURATION_HISTOGRAM
        );
        assert_eq!(
            "Security.HttpsFirstMode.InterstitialReason",
            INTERSTITIAL_REASON_HISTOGRAM
        );
    }

    #[test]
    fn navigation_event_is_recorded_per_reason() {
        let h = Histograms::default();
        let engagement = state_with(|s| s.enabled_by_engagement_heuristic = true);
        record_https_first_mode_navigation(&h, Event::UpgradeSucceeded, &engagement);
        assert_eq!(vec![1], h.samples(EVENT_HISTOGRAM));
        assert_eq!(
            vec![1],
            h.samples(EVENT_HISTOGRAM_WITH_ENGAGEMENT_HEURISTIC)
        );
        assert!(h.samples(EVENT_HISTOGRAM_WITH_ESB_PAIRING).is_empty());

        // With the UI setting on, the engagement histogram is not recorded.
        let pref_and_engagement = state_with(|s| {
            s.enabled_by_pref = true;
            s.enabled_by_engagement_heuristic = true;
        });
        record_https_first_mode_navigation(&h, Event::UpgradeFailed, &pref_and_engagement);
        assert_eq!(vec![1, 2], h.samples(EVENT_HISTOGRAM));
        assert_eq!(
            vec![1],
            h.samples(EVENT_HISTOGRAM_WITH_ENGAGEMENT_HEURISTIC)
        );

        // In balanced mode the engagement histogram is not recorded either.
        let balanced = state_with(|s| {
            s.enabled_in_balanced_mode = true;
            s.enabled_by_engagement_heuristic = true;
        });
        record_https_first_mode_navigation(&h, Event::UpgradeAttempted, &balanced);
        assert_eq!(
            vec![1],
            h.samples(EVENT_HISTOGRAM_WITH_ENGAGEMENT_HEURISTIC)
        );

        let esb = state_with(|s| s.enabled_by_esb_pairing = true);
        record_https_first_mode_navigation(&h, Event::UpgradeNotAttempted, &esb);
        assert_eq!(vec![7], h.samples(EVENT_HISTOGRAM_WITH_ESB_PAIRING));
    }

    #[test]
    fn security_level_state_and_counts() {
        let h = Histograms::default();
        record_navigation_request_security_level(&h, NavigationRequestSecurityLevel::Upgraded);
        record_site_engagement_heuristic_state(&h, SiteEngagementHeuristicState::Disabled);
        record_site_engagement_heuristic_current_host_counts(&h, 3, 9);
        record_site_engagement_heuristic_enforcement_duration(&h, TimeDelta::from_millis(250));
        assert_eq!(
            vec![5],
            h.samples(NAVIGATION_REQUEST_SECURITY_LEVEL_HISTOGRAM)
        );
        assert_eq!(
            vec![1],
            h.samples(SITE_ENGAGEMENT_HEURISTIC_STATE_HISTOGRAM)
        );
        assert_eq!(
            vec![3],
            h.samples(SITE_ENGAGEMENT_HEURISTIC_HOST_COUNT_HISTOGRAM)
        );
        assert_eq!(
            vec![9],
            h.samples(SITE_ENGAGEMENT_HEURISTIC_ACCUMULATED_HOST_COUNT_HISTOGRAM)
        );
        assert_eq!(
            vec![250],
            h.samples(SITE_ENGAGEMENT_HEURISTIC_ENFORCEMENT_DURATION_HISTOGRAM)
        );
    }

    #[test]
    fn interstitial_reason_priority() {
        assert_eq!(
            InterstitialReason::Unknown,
            get_interstitial_reason(&HttpInterstitialState::default())
        );
        let all = HttpInterstitialState {
            enabled_by_pref: true,
            enabled_by_incognito: true,
            enabled_by_isolated_mode: true,
            enabled_by_engagement_heuristic: true,
            enabled_by_advanced_protection: true,
            enabled_by_typically_secure_browsing: true,
            enabled_in_balanced_mode: true,
            enabled_by_esb_pairing: true,
        };
        assert_eq!(
            InterstitialReason::AdvancedProtection,
            get_interstitial_reason(&all)
        );
        let without_ap = HttpInterstitialState {
            enabled_by_advanced_protection: false,
            ..all
        };
        assert_eq!(
            InterstitialReason::SiteEngagementHeuristic,
            get_interstitial_reason(&without_ap)
        );
        let incognito_and_isolated = state_with(|s| {
            s.enabled_by_incognito = true;
            s.enabled_by_isolated_mode = true;
        });
        assert_eq!(
            InterstitialReason::Incognito,
            get_interstitial_reason(&incognito_and_isolated)
        );
        let isolated = state_with(|s| s.enabled_by_isolated_mode = true);
        assert_eq!(
            InterstitialReason::IsolatedMode,
            get_interstitial_reason(&isolated)
        );
        let balanced = state_with(|s| s.enabled_in_balanced_mode = true);
        assert_eq!(
            InterstitialReason::Balanced,
            get_interstitial_reason(&balanced)
        );
    }

    #[test]
    fn interstitial_reason_is_recorded() {
        let h = Histograms::default();
        record_interstitial_reason(&h, &state_with(|s| s.enabled_by_pref = true));
        assert_eq!(vec![1], h.samples(INTERSTITIAL_REASON_HISTOGRAM));
    }

    #[test]
    fn int_sample_keeps_low_bits() {
        assert_eq!(5, int_sample(5));
        assert_eq!(-1, int_sample(usize::MAX));
    }
}
