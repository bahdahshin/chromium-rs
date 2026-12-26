// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/common/hashprefix_realtime/hash_realtime_utils.{h,cc}`.
//!
//! The C++ `kPretendHasGoogleChromeBranding` global is a thread-local here,
//! because the unit tests run on several threads.

use std::cell::Cell;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
    FullHash_FullHashDetail, ThreatAttribute, ThreatType,
};
use components_prefs_s2::pref_service::PrefService;
use components_safe_browsing_s2::features::{
    HASH_PREFIX_REAL_TIME_LOOKUPS, HASH_PREFIX_REAL_TIME_LOOKUPS_OHTTP_KEY_SERVICE_FOR_ESB,
    HASH_PREFIX_REAL_TIME_LOOKUPS_ON_INCOGNITO_AND_GUEST,
    HASH_PREFIX_REAL_TIME_LOOKUPS_SAMPLE_PING,
};
use components_safe_browsing_s2::utils::can_get_reputation_of_url;
use components_variations_s1::pref_names::VARIATIONS_COUNTRY;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

use crate::safe_browsing_prefs::{
    are_hash_prefix_real_time_lookups_allowed_by_policy, get_safe_browsing_state,
    prefs as sb_prefs, SafeBrowsingState,
};
use crate::safebrowsing_constants::get_excluded_countries;

/// `kHashPrefixLength`, in bytes.
pub const HASH_PREFIX_LENGTH: usize = 4;
/// `kFullHashLength`, in bytes.
pub const FULL_HASH_LENGTH: usize = 32;

/// `HashRealTimeSelection`: which hash-prefix real-time lookup should be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HashRealTimeSelection {
    /// There should not be any lookup.
    None = 0,
    /// The lookup performed should use the native HashRealTimeService. This is
    /// relevant to Desktop and iOS.
    HashRealTimeService = 1,
    /// The lookup performed should use the database manager. This is relevant
    /// to Android (Chrome and WebView).
    DatabaseManager = 2,
    /// Only background lookups can be performed, and they should use the
    /// native HashRealTimeService. Relevant to Desktop only.
    HashRealTimeServiceBackgroundOnly = 3,
    /// Only background lookups can be performed, and they should use the
    /// database manager. Relevant to Android (Chrome).
    DatabaseManagerBackgroundOnly = 4,
}

thread_local! {
    /// `kPretendHasGoogleChromeBranding`. Set by
    /// [`GoogleChromeBrandingPretenderForTesting`] on this thread.
    static PRETEND_HAS_GOOGLE_CHROME_BRANDING: Cell<bool> = const { Cell::new(false) };
}

/// Pretends that the build has Google Chrome branding, for tests. The
/// override lasts while this object is in scope on the current thread. The
/// destructor clears it, and [`Self::stop_applying_branding`] clears it early.
#[must_use = "the branding is applied only while this object is alive"]
pub struct GoogleChromeBrandingPretenderForTesting {
    _not_send: std::marker::PhantomData<*const ()>,
}

impl GoogleChromeBrandingPretenderForTesting {
    /// Sets the override.
    pub fn new() -> Self {
        PRETEND_HAS_GOOGLE_CHROME_BRANDING.with(|c| c.set(true));
        Self {
            _not_send: std::marker::PhantomData,
        }
    }

    /// Stops applying branding, before this object goes out of scope.
    pub fn stop_applying_branding(&self) {
        PRETEND_HAS_GOOGLE_CHROME_BRANDING.with(|c| c.set(false));
    }
}

impl Default for GoogleChromeBrandingPretenderForTesting {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for GoogleChromeBrandingPretenderForTesting {
    fn drop(&mut self) {
        self.stop_applying_branding();
    }
}

/// `HasGoogleChromeBranding`. The Linux and ChromeOS builds of this port are
/// not Google Chrome branded, so this is the pretender's value.
fn has_google_chrome_branding() -> bool {
    PRETEND_HAS_GOOGLE_CHROME_BRANDING.with(Cell::get)
}

/// `HashRealTimeSelectionConfiguringPrefs`: the prefs that change the result
/// of [`determine_hash_real_time_selection`] and [`are_ohttp_key_fetches_enabled`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HashRealTimeSelectionConfiguringPrefs {
    pub profile_prefs: Vec<&'static str>,
    pub local_state_prefs: Vec<&'static str>,
}

/// The `variations::VariationsService` part that
/// `GetCountryCode` needs. The class is not in the crates, so a caller that
/// has one implements this trait.
pub trait LatestCountry {
    /// `VariationsService::GetLatestCountry()`.
    fn get_latest_country(&self) -> Option<String>;
}

/// `CanCheckUrl`. Records `SafeBrowsing.HPRT.CanGetReputationOfUrl`.
#[must_use]
pub fn can_check_url<D: UrlFunctions>(deps: &D, histograms: &Histograms, url: &GURL) -> bool {
    let can_check_reputation = can_get_reputation_of_url(deps, url);
    histograms.record(
        "SafeBrowsing.HPRT.CanGetReputationOfUrl",
        i64::from(can_check_reputation),
    );
    can_check_reputation
}

/// `IsHashDetailRelevant`. Whether the full hash detail is relevant for
/// hash-prefix real-time lookups.
#[must_use]
pub fn is_hash_detail_relevant(detail: &FullHash_FullHashDetail) -> bool {
    let mut has_canary = false;
    let mut has_frame_only = false;
    for attribute_value in &detail.attributes {
        // LINT.IfChange(ThreatAttribute)
        if *attribute_value == ThreatAttribute::CANARY {
            has_canary = true;
        } else if *attribute_value == ThreatAttribute::FRAME_ONLY {
            has_frame_only = true;
        }
        // THREAT_ATTRIBUTE_UNSPECIFIED and the other values are ignored.
        // LINT.ThenChange(//components/safe_browsing/core/common/proto/safebrowsingv5.proto:ThreatAttribute)
    }

    // CANARY and FRAME_ONLY should not be set at the same time.
    if has_canary && has_frame_only {
        return false;
    }

    // CANARY should only be attached with SOCIAL_ENGINEERING,
    // ABUSIVE_EXPERIENCE_VIOLATION, BETTER_ADS_VIOLATION. Only
    // SOCIAL_ENGINEERING is relevant to hash real time checks (the others
    // are not frame URLs), so only checking SOCIAL_ENGINEERING here.
    // LINT.IfChange(ThreatType)
    match detail.threat_type {
        ThreatType::SOCIAL_ENGINEERING => {
            // Social Engineering supports both warning (CANARY) and enforcement.
            true
        }
        ThreatType::MALWARE | ThreatType::UNWANTED_SOFTWARE | ThreatType::TRICK_TO_BILL => {
            // These types only support enforcement; CANARY is invalid.
            !has_canary
        }
        // The other types are not supported or relevant for HPRT queries,
        // including THREAT_TYPE_UNSPECIFIED and unknown values.
        _ => false,
        // LINT.ThenChange(//components/safe_browsing/core/common/proto/safebrowsingv5.proto:ThreatType)
    }
}

/// `IsHashRealTimeLookupEligibleInSession`. Whether hash-prefix real-time
/// lookups are possible for the browser session.
#[must_use]
pub fn is_hash_real_time_lookup_eligible_in_session(features: &FeatureList) -> bool {
    has_google_chrome_branding() && features.is_enabled(&HASH_PREFIX_REAL_TIME_LOOKUPS)
}

/// `IsHashRealTimeLookupEligibleInLocation`. A `None` country is eligible.
#[must_use]
pub fn is_hash_real_time_lookup_eligible_in_location(latest_country: Option<&str>) -> bool {
    match latest_country {
        None => true,
        Some(country) => !get_excluded_countries()
            .iter()
            .any(|excluded| excluded == country),
    }
}

/// `IsHashRealTimeLookupEligibleInSessionAndLocation`.
#[must_use]
pub fn is_hash_real_time_lookup_eligible_in_session_and_location(
    features: &FeatureList,
    latest_country: Option<&str>,
) -> bool {
    is_hash_real_time_lookup_eligible_in_session(features)
        && is_hash_real_time_lookup_eligible_in_location(latest_country)
}

/// `GetCountryCode`. Returns `None` when there is no variations service.
#[must_use]
pub fn get_country_code(variations_service: Option<&dyn LatestCountry>) -> Option<String> {
    variations_service.and_then(LatestCountry::get_latest_country)
}

/// `IsBackgroundLookupEligible`.
fn is_background_lookup_eligible(
    safe_browsing_state: SafeBrowsingState,
    are_background_lookups_allowed: bool,
    features: &FeatureList,
) -> bool {
    // Check feature flag after ESB check so that the Finch experiment
    // groups only include clients that can send sample pings.
    safe_browsing_state == SafeBrowsingState::EnhancedProtection
        && are_background_lookups_allowed
        && features.is_enabled(&HASH_PREFIX_REAL_TIME_LOOKUPS_SAMPLE_PING)
}

/// `CommonRequirements`.
#[derive(Clone, Copy, Debug)]
struct CommonRequirements {
    /// Whether the user's browser session and country location are eligible.
    eligible_for_session_and_location: bool,
    /// Whether the user's Safe Browsing protection state is eligible.
    eligible_for_safe_browsing_state: bool,
    /// Whether hash-prefix real-time lookups are allowed by enterprise policy.
    allowed_by_policy: bool,
}

impl CommonRequirements {
    /// `AreAllMet`: whether all common requirements are met.
    fn are_all_met(&self) -> bool {
        self.eligible_for_session_and_location
            && self.eligible_for_safe_browsing_state
            && self.allowed_by_policy
    }
}

fn get_common_requirements(
    prefs: &PrefService,
    features: &FeatureList,
    latest_country: Option<&str>,
    eligible_for_safe_browsing_state: bool,
) -> CommonRequirements {
    CommonRequirements {
        eligible_for_session_and_location:
            is_hash_real_time_lookup_eligible_in_session_and_location(features, latest_country),
        eligible_for_safe_browsing_state,
        allowed_by_policy: are_hash_prefix_real_time_lookups_allowed_by_policy(prefs),
    }
}

/// `DetermineHashRealTimeSelection`. Which hash-prefix real-time lookup should
/// be used. If `log_usage_histograms` is true, it also records why lookups are
/// not available. `latest_country` is `None` when the location is considered
/// eligible.
#[must_use]
pub fn determine_hash_real_time_selection(
    is_off_the_record: bool,
    prefs: &PrefService,
    features: &FeatureList,
    latest_country: Option<&str>,
    log_usage_histograms: bool,
    are_background_lookups_allowed: bool,
    histograms: &Histograms,
) -> HashRealTimeSelection {
    let safe_browsing_state = get_safe_browsing_state(prefs);

    // Enhanced Protection only uses HPRT for background sample pings in regular
    // mode, but is eligible for foreground HPRT lookups when off-the-record.
    let sb_state_eligible_for_foreground_lookup = safe_browsing_state
        == SafeBrowsingState::StandardProtection
        || (safe_browsing_state == SafeBrowsingState::EnhancedProtection && is_off_the_record);
    let only_background_lookup_eligible = !sb_state_eligible_for_foreground_lookup
        && is_background_lookup_eligible(
            safe_browsing_state,
            are_background_lookups_allowed,
            features,
        );

    let common_requirements = get_common_requirements(
        prefs,
        features,
        latest_country,
        sb_state_eligible_for_foreground_lookup || only_background_lookup_eligible,
    );

    // (histogram suffix, whether the requirement passes)
    let requirements: [(&str, bool); 4] = [
        (
            "IneligibleForSessionOrLocation",
            common_requirements.eligible_for_session_and_location,
        ),
        // The main required gating is just `!is_off_the_record ||
        // IsEnabled(kHashPrefixRealTimeLookupsOnIncognitoAndGuest)`. The other
        // requirements are checked too, so that the Finch study is not
        // activated when lookups are ineligible for other reasons.
        (
            "OffTheRecord",
            !is_off_the_record
                || (common_requirements.are_all_met()
                    && features.is_enabled(&HASH_PREFIX_REAL_TIME_LOOKUPS_ON_INCOGNITO_AND_GUEST)),
        ),
        (
            "IneligibleForSafeBrowsingState",
            common_requirements.eligible_for_safe_browsing_state,
        ),
        ("NotAllowedByPolicy", common_requirements.allowed_by_policy),
    ];

    let mut can_do_lookup = true;
    for (suffix, passes_requirement) in requirements {
        if !passes_requirement {
            can_do_lookup = false;
        }
        if log_usage_histograms {
            histograms.record(
                &format!("SafeBrowsing.HPRT.Ineligible.{suffix}"),
                i64::from(!passes_requirement),
            );
        }
    }

    if log_usage_histograms {
        histograms.record(
            "SafeBrowsing.HPRT.Ineligible.NoGoogleChromeBranding",
            i64::from(!has_google_chrome_branding()),
        );
        histograms.record(
            "SafeBrowsing.HPRT.Ineligible.FeatureOff",
            i64::from(!features.is_enabled(&HASH_PREFIX_REAL_TIME_LOOKUPS)),
        );
        histograms.record(
            "SafeBrowsing.HPRT.Ineligible.IneligibleForLocation",
            i64::from(!is_hash_real_time_lookup_eligible_in_location(
                latest_country,
            )),
        );
    }

    // This is the non-Android branch. Android is not a target of this port.
    if !can_do_lookup {
        HashRealTimeSelection::None
    } else if only_background_lookup_eligible {
        HashRealTimeSelection::HashRealTimeServiceBackgroundOnly
    } else {
        HashRealTimeSelection::HashRealTimeService
    }
}

/// `AreOhttpKeyFetchesEnabled`. Whether OHTTP key fetches should be enabled.
/// This is the non-Android branch: Android always returns false in C++.
#[must_use]
pub fn are_ohttp_key_fetches_enabled(
    prefs: &PrefService,
    features: &FeatureList,
    latest_country: Option<&str>,
    are_background_lookups_allowed: bool,
) -> bool {
    let safe_browsing_state = get_safe_browsing_state(prefs);
    let eligible_for_safe_browsing_state = safe_browsing_state
        == SafeBrowsingState::StandardProtection
        || (safe_browsing_state == SafeBrowsingState::EnhancedProtection
            && features.is_enabled(&HASH_PREFIX_REAL_TIME_LOOKUPS_OHTTP_KEY_SERVICE_FOR_ESB))
        || is_background_lookup_eligible(
            safe_browsing_state,
            are_background_lookups_allowed,
            features,
        );
    get_common_requirements(
        prefs,
        features,
        latest_country,
        eligible_for_safe_browsing_state,
    )
    .are_all_met()
}

/// `GetHashRealTimeSelectionConfiguringPrefs`. The prefs that modify the
/// outcome of [`determine_hash_real_time_selection`] and
/// [`are_ohttp_key_fetches_enabled`].
#[must_use]
pub fn get_hash_real_time_selection_configuring_prefs() -> HashRealTimeSelectionConfiguringPrefs {
    HashRealTimeSelectionConfiguringPrefs {
        profile_prefs: vec![
            sb_prefs::SAFE_BROWSING_ENABLED,
            sb_prefs::SAFE_BROWSING_ENHANCED,
            sb_prefs::HASH_PREFIX_REAL_TIME_CHECKS_ALLOWED_BY_POLICY,
        ],
        // `kVariationsCountry` is used by `VariationsService::GetLatestCountry`.
        local_state_prefs: vec![VARIATIONS_COUNTRY],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::safe_browsing_prefs::{
        prefs as sb_prefs, register_profile_prefs, set_safe_browsing_state, SafeBrowsingState,
    };
    use crate::test_support::make_service;
    use chromium_base::time::TestClock;
    use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
        FullHash_FullHashDetail, ThreatAttribute, ThreatType,
    };
    use components_safe_browsing_s2::features::{
        HASH_PREFIX_REAL_TIME_LOOKUPS_OHTTP_KEY_SERVICE_FOR_ESB,
        HASH_PREFIX_REAL_TIME_LOOKUPS_ON_INCOGNITO_AND_GUEST,
    };
    use url_parse_s1::{gurl, Url};

    fn detail(threat_type: ThreatType, attributes: &[ThreatAttribute]) -> FullHash_FullHashDetail {
        FullHash_FullHashDetail {
            threat_type,
            attributes: attributes.to_vec(),
            ..FullHash_FullHashDetail::default()
        }
    }

    #[test]
    fn can_check_url_cases() {
        let histograms = Histograms::default();
        let can_check = |url: &str| {
            let url = gurl(url);
            assert!(url.is_valid(), "{url:?}");
            can_check_url(&Url::default(), &histograms, &url)
        };
        // Yes: HTTPS and main-frame URL.
        assert!(can_check("https://example.test/path"));
        // Yes: HTTP and main-frame URL.
        assert!(can_check("http://example.test/path"));
        // No: The URL scheme is not HTTP/HTTPS.
        assert!(!can_check("ftp://example.test/path"));
        // No: It's localhost.
        assert!(!can_check("http://localhost/path"));
        // No: The host is an IP address, but is not publicly routable.
        assert!(!can_check("http://0.0.0.0"));
        // Yes: The host is an IP address and is publicly routable.
        assert!(can_check("http://1.0.0.0"));
        // No: Hostname does not have at least 1 dot.
        assert!(!can_check("https://example/path"));
        // No: Hostname does not have at least 3 characters.
        assert!(!can_check("https://e./path"));
        assert_eq!(
            histograms
                .samples("SafeBrowsing.HPRT.CanGetReputationOfUrl")
                .len(),
            8
        );
    }

    #[test]
    fn is_hash_detail_relevant_cases() {
        use ThreatAttribute as A;
        use ThreatType as T;
        assert!(is_hash_detail_relevant(&detail(T::MALWARE, &[])));
        assert!(is_hash_detail_relevant(&detail(T::SOCIAL_ENGINEERING, &[])));
        assert!(is_hash_detail_relevant(&detail(T::UNWANTED_SOFTWARE, &[])));
        // The iOS branch, which rejects CANARY, is not ported.
        assert!(is_hash_detail_relevant(&detail(
            T::SOCIAL_ENGINEERING,
            &[A::CANARY]
        )));
        assert!(!is_hash_detail_relevant(&detail(T::MALWARE, &[A::CANARY])));
        assert!(!is_hash_detail_relevant(&detail(
            T::UNWANTED_SOFTWARE,
            &[A::CANARY]
        )));
        assert!(!is_hash_detail_relevant(&detail(
            T::TRICK_TO_BILL,
            &[A::CANARY]
        )));
        assert!(is_hash_detail_relevant(&detail(
            T::SOCIAL_ENGINEERING,
            &[A::FRAME_ONLY]
        )));
        assert!(is_hash_detail_relevant(&detail(
            T::MALWARE,
            &[A::FRAME_ONLY]
        )));
        assert!(is_hash_detail_relevant(&detail(
            T::UNWANTED_SOFTWARE,
            &[A::FRAME_ONLY]
        )));
        assert!(is_hash_detail_relevant(&detail(
            T::TRICK_TO_BILL,
            &[A::FRAME_ONLY]
        )));
        assert!(!is_hash_detail_relevant(&detail(
            T::SOCIAL_ENGINEERING,
            &[A::CANARY, A::FRAME_ONLY]
        )));
        assert!(is_hash_detail_relevant(&detail(T::TRICK_TO_BILL, &[])));
        assert!(!is_hash_detail_relevant(&detail(
            T::POTENTIALLY_HARMFUL_APPLICATION,
            &[]
        )));
        assert!(!is_hash_detail_relevant(&detail(
            T::NOTIFICATION_ABUSE,
            &[]
        )));
        assert!(!is_hash_detail_relevant(&detail(
            T::ABUSIVE_EXPERIENCE_VIOLATION,
            &[]
        )));
        assert!(!is_hash_detail_relevant(&detail(
            T::BETTER_ADS_VIOLATION,
            &[]
        )));
    }

    #[test]
    fn eligible_in_session_yes() {
        let _apply_branding = GoogleChromeBrandingPretenderForTesting::new();
        let mut features = FeatureList::default();
        features.set_enabled(&HASH_PREFIX_REAL_TIME_LOOKUPS, true);
        assert!(is_hash_real_time_lookup_eligible_in_session(&features));
    }

    #[test]
    fn eligible_in_session_feature_off() {
        let _apply_branding = GoogleChromeBrandingPretenderForTesting::new();
        let mut features = FeatureList::default();
        features.set_enabled(&HASH_PREFIX_REAL_TIME_LOOKUPS, false);
        assert!(!is_hash_real_time_lookup_eligible_in_session(&features));
    }

    #[test]
    fn eligible_in_session_google_chrome_branding_off() {
        // Without the pretender, the unbranded build is not eligible.
        let mut features = FeatureList::default();
        features.set_enabled(&HASH_PREFIX_REAL_TIME_LOOKUPS, true);
        assert!(!is_hash_real_time_lookup_eligible_in_session(&features));
    }

    #[test]
    fn eligible_in_session_and_location() {
        struct TestCase {
            is_feature_on: bool,
            has_google_chrome_branding: bool,
            latest_country: Option<&'static str>,
            expected_eligibility: bool,
        }
        let test_cases = [
            // Lookups eligible when no country is provided.
            TestCase {
                is_feature_on: true,
                has_google_chrome_branding: true,
                latest_country: None,
                expected_eligibility: true,
            },
            // Lookups eligible for US.
            TestCase {
                is_feature_on: true,
                has_google_chrome_branding: true,
                latest_country: Some("us"),
                expected_eligibility: true,
            },
            // Lookups ineligible for CN.
            TestCase {
                is_feature_on: true,
                has_google_chrome_branding: true,
                latest_country: Some("cn"),
                expected_eligibility: false,
            },
            // Lookups ineligible when the feature is disabled.
            TestCase {
                is_feature_on: false,
                has_google_chrome_branding: true,
                latest_country: None,
                expected_eligibility: false,
            },
            // Lookups ineligible because it's not a branded build.
            TestCase {
                is_feature_on: true,
                has_google_chrome_branding: false,
                latest_country: None,
                expected_eligibility: false,
            },
        ];
        for test_case in test_cases {
            let apply_branding = GoogleChromeBrandingPretenderForTesting::new();
            let mut features = FeatureList::default();
            features.set_enabled(&HASH_PREFIX_REAL_TIME_LOOKUPS, test_case.is_feature_on);
            if !test_case.has_google_chrome_branding {
                apply_branding.stop_applying_branding();
            }
            assert_eq!(
                is_hash_real_time_lookup_eligible_in_session_and_location(
                    &features,
                    test_case.latest_country
                ),
                test_case.expected_eligibility
            );
        }
    }

    #[derive(Clone, Copy)]
    struct SelectionCase {
        safe_browsing_state: SafeBrowsingState,
        is_off_the_record: bool,
        is_feature_on: bool,
        is_background_hprt_lookup_feature_on: bool,
        is_ohttp_key_service_esb_feature_on: bool,
        is_incognito_hprt_lookup_feature_on: bool,
        has_google_chrome_branding: bool,
        latest_country: Option<&'static str>,
        lookups_allowed_by_policy: Option<bool>,
        expected_selection: HashRealTimeSelection,
        expected_ohttp_key_fetches_enabled: bool,
        are_background_lookups_allowed: bool,
        expected_log_usage_histograms: bool,
        expected_ineligible_for_session_or_location_log: bool,
        expected_off_the_record_log: bool,
        expected_ineligible_for_safe_browsing_state_log: bool,
        expected_not_allowed_by_policy_log: bool,
        expected_no_google_chrome_branding_log: bool,
        expected_feature_off_log: bool,
        expected_ineligible_for_location_log: bool,
    }

    const ENABLED: HashRealTimeSelection = HashRealTimeSelection::HashRealTimeService;
    const ENABLED_BACKGROUND: HashRealTimeSelection =
        HashRealTimeSelection::HashRealTimeServiceBackgroundOnly;
    const NONE: HashRealTimeSelection = HashRealTimeSelection::None;

    impl Default for SelectionCase {
        fn default() -> Self {
            Self {
                safe_browsing_state: SafeBrowsingState::StandardProtection,
                is_off_the_record: false,
                is_feature_on: true,
                is_background_hprt_lookup_feature_on: true,
                is_ohttp_key_service_esb_feature_on: true,
                is_incognito_hprt_lookup_feature_on: false,
                has_google_chrome_branding: true,
                latest_country: None,
                lookups_allowed_by_policy: None,
                expected_selection: NONE,
                // Non-Android: OHTTP key fetches are enabled.
                expected_ohttp_key_fetches_enabled: true,
                are_background_lookups_allowed: false,
                expected_log_usage_histograms: true,
                expected_ineligible_for_session_or_location_log: false,
                expected_off_the_record_log: false,
                expected_ineligible_for_safe_browsing_state_log: false,
                expected_not_allowed_by_policy_log: false,
                expected_no_google_chrome_branding_log: false,
                expected_feature_off_log: false,
                expected_ineligible_for_location_log: false,
            }
        }
    }

    fn selection_cases() -> Vec<SelectionCase> {
        use SafeBrowsingState as S;
        let d = SelectionCase::default;
        vec![
            SelectionCase {
                expected_selection: ENABLED,
                ..d()
            },
            // Lookups disabled due to being off the record when
            // kHashPrefixRealTimeLookupsOnIncognitoAndGuest is disabled. OHTTP
            // key fetches are still enabled.
            SelectionCase {
                is_off_the_record: true,
                is_incognito_hprt_lookup_feature_on: false,
                expected_selection: NONE,
                expected_off_the_record_log: true,
                ..d()
            },
            // Foreground HPRT lookups enabled off the record for SSB users.
            SelectionCase {
                safe_browsing_state: S::StandardProtection,
                is_off_the_record: true,
                is_incognito_hprt_lookup_feature_on: true,
                expected_selection: ENABLED,
                ..d()
            },
            // Foreground HPRT lookups enabled off the record for ESB users,
            // even if background lookups are allowed.
            SelectionCase {
                safe_browsing_state: S::EnhancedProtection,
                is_off_the_record: true,
                is_background_hprt_lookup_feature_on: true,
                is_incognito_hprt_lookup_feature_on: true,
                expected_selection: ENABLED,
                are_background_lookups_allowed: true,
                ..d()
            },
            // Foreground HPRT lookups enabled off the record for ESB users,
            // even if background lookups are not allowed.
            SelectionCase {
                safe_browsing_state: S::EnhancedProtection,
                is_off_the_record: true,
                is_background_hprt_lookup_feature_on: false,
                is_incognito_hprt_lookup_feature_on: true,
                expected_selection: ENABLED,
                are_background_lookups_allowed: false,
                ..d()
            },
            // Lookups disabled off the record when Safe Browsing is disabled.
            SelectionCase {
                safe_browsing_state: S::NoSafeBrowsing,
                is_off_the_record: true,
                is_incognito_hprt_lookup_feature_on: true,
                expected_selection: NONE,
                expected_ohttp_key_fetches_enabled: false,
                expected_off_the_record_log: true,
                expected_ineligible_for_safe_browsing_state_log: true,
                ..d()
            },
            // Lookups disabled when Safe Browsing is disabled.
            SelectionCase {
                safe_browsing_state: S::NoSafeBrowsing,
                expected_selection: NONE,
                expected_ohttp_key_fetches_enabled: false,
                expected_ineligible_for_safe_browsing_state_log: true,
                ..d()
            },
            // Lookups disabled because the feature is disabled.
            SelectionCase {
                is_feature_on: false,
                expected_selection: NONE,
                expected_ohttp_key_fetches_enabled: false,
                expected_ineligible_for_session_or_location_log: true,
                expected_feature_off_log: true,
                ..d()
            },
            // Lookups disabled because it's not a branded build.
            SelectionCase {
                has_google_chrome_branding: false,
                expected_selection: NONE,
                expected_ohttp_key_fetches_enabled: false,
                expected_ineligible_for_session_or_location_log: true,
                expected_no_google_chrome_branding_log: true,
                ..d()
            },
            // Lookups allowed for US.
            SelectionCase {
                latest_country: Some("us"),
                expected_selection: ENABLED,
                ..d()
            },
            // Lookups disabled for CN.
            SelectionCase {
                latest_country: Some("cn"),
                expected_selection: NONE,
                expected_ohttp_key_fetches_enabled: false,
                expected_ineligible_for_session_or_location_log: true,
                expected_ineligible_for_location_log: true,
                ..d()
            },
            // Lookups allowed because policy allows them.
            SelectionCase {
                lookups_allowed_by_policy: Some(true),
                expected_selection: ENABLED,
                ..d()
            },
            // Lookups disabled because policy prevents them.
            SelectionCase {
                lookups_allowed_by_policy: Some(false),
                expected_selection: NONE,
                expected_ohttp_key_fetches_enabled: false,
                expected_not_allowed_by_policy_log: true,
                ..d()
            },
            // Background HPRT lookups disabled even when the feature is on and
            // the background parameter is true for SSB users.
            SelectionCase {
                safe_browsing_state: S::StandardProtection,
                is_background_hprt_lookup_feature_on: true,
                expected_selection: ENABLED,
                are_background_lookups_allowed: true,
                ..d()
            },
            // The next 4 test cases test ESB lookups.
            // OHTTP key fetches are enabled for ESB when the ESB OHTTP feature is on.
            SelectionCase {
                safe_browsing_state: S::EnhancedProtection,
                is_background_hprt_lookup_feature_on: false,
                is_ohttp_key_service_esb_feature_on: true,
                expected_selection: NONE,
                are_background_lookups_allowed: false,
                expected_ineligible_for_safe_browsing_state_log: true,
                ..d()
            },
            // Background HPRT lookups enabled when the sample ping feature is on
            // and background lookups are allowed.
            SelectionCase {
                safe_browsing_state: S::EnhancedProtection,
                is_background_hprt_lookup_feature_on: true,
                is_ohttp_key_service_esb_feature_on: false,
                expected_selection: ENABLED_BACKGROUND,
                are_background_lookups_allowed: true,
                ..d()
            },
            // Background HPRT lookups and normal lookups disabled when the
            // sample ping feature is on but background lookups are not allowed.
            SelectionCase {
                safe_browsing_state: S::EnhancedProtection,
                is_background_hprt_lookup_feature_on: true,
                is_ohttp_key_service_esb_feature_on: false,
                expected_selection: NONE,
                expected_ohttp_key_fetches_enabled: false,
                are_background_lookups_allowed: false,
                expected_ineligible_for_safe_browsing_state_log: true,
                ..d()
            },
            // Background HPRT lookups and normal lookups disabled when the
            // sample ping feature is off but background lookups are allowed.
            SelectionCase {
                safe_browsing_state: S::EnhancedProtection,
                is_background_hprt_lookup_feature_on: false,
                is_ohttp_key_service_esb_feature_on: false,
                expected_selection: NONE,
                expected_ohttp_key_fetches_enabled: false,
                are_background_lookups_allowed: true,
                expected_ineligible_for_safe_browsing_state_log: true,
                ..d()
            },
        ]
    }

    fn expect_histogram(histograms: &Histograms, name: &str, expected: bool) {
        assert_eq!(
            histograms.samples(name),
            vec![i64::from(expected)],
            "histogram {name}"
        );
    }

    fn check_usage_histograms(histograms: &Histograms, test_case: &SelectionCase) {
        expect_histogram(
            histograms,
            "SafeBrowsing.HPRT.Ineligible.IneligibleForSessionOrLocation",
            test_case.expected_ineligible_for_session_or_location_log,
        );
        expect_histogram(
            histograms,
            "SafeBrowsing.HPRT.Ineligible.OffTheRecord",
            test_case.expected_off_the_record_log,
        );
        expect_histogram(
            histograms,
            "SafeBrowsing.HPRT.Ineligible.IneligibleForSafeBrowsingState",
            test_case.expected_ineligible_for_safe_browsing_state_log,
        );
        expect_histogram(
            histograms,
            "SafeBrowsing.HPRT.Ineligible.NotAllowedByPolicy",
            test_case.expected_not_allowed_by_policy_log,
        );
        expect_histogram(
            histograms,
            "SafeBrowsing.HPRT.Ineligible.NoGoogleChromeBranding",
            test_case.expected_no_google_chrome_branding_log,
        );
        expect_histogram(
            histograms,
            "SafeBrowsing.HPRT.Ineligible.FeatureOff",
            test_case.expected_feature_off_log,
        );
        expect_histogram(
            histograms,
            "SafeBrowsing.HPRT.Ineligible.IneligibleForLocation",
            test_case.expected_ineligible_for_location_log,
        );
    }

    fn check_no_usage_histograms(histograms: &Histograms) {
        for name in [
            "SafeBrowsing.HPRT.Ineligible.IneligibleForSessionOrLocation",
            "SafeBrowsing.HPRT.Ineligible.OffTheRecord",
            "SafeBrowsing.HPRT.Ineligible.IneligibleForSafeBrowsingState",
            "SafeBrowsing.HPRT.Ineligible.NotAllowedByPolicy",
            "SafeBrowsing.HPRT.Ineligible.NoGoogleChromeBranding",
            "SafeBrowsing.HPRT.Ineligible.FeatureOff",
            "SafeBrowsing.HPRT.Ineligible.IneligibleForLocation",
        ] {
            assert_eq!(histograms.total(name), 0, "histogram {name}");
        }
    }

    #[test]
    fn determine_selection_and_ohttp_key_fetches_enabled() {
        for test_case in selection_cases() {
            let apply_branding = GoogleChromeBrandingPretenderForTesting::new();
            let mut features = FeatureList::default();
            features.set_enabled(&HASH_PREFIX_REAL_TIME_LOOKUPS, test_case.is_feature_on);
            features.set_enabled(
                &HASH_PREFIX_REAL_TIME_LOOKUPS_SAMPLE_PING,
                test_case.is_background_hprt_lookup_feature_on,
            );
            features.set_enabled(
                &HASH_PREFIX_REAL_TIME_LOOKUPS_OHTTP_KEY_SERVICE_FOR_ESB,
                test_case.is_ohttp_key_service_esb_feature_on,
            );
            features.set_enabled(
                &HASH_PREFIX_REAL_TIME_LOOKUPS_ON_INCOGNITO_AND_GUEST,
                test_case.is_incognito_hprt_lookup_feature_on,
            );
            if !test_case.has_google_chrome_branding {
                apply_branding.stop_applying_branding();
            }
            let (prefs, _store) = make_service(|registry| {
                register_profile_prefs(registry, &features);
            });
            set_safe_browsing_state(
                &prefs,
                &features,
                &TestClock::default(),
                test_case.safe_browsing_state,
                false,
                false,
            );
            if let Some(allowed) = test_case.lookups_allowed_by_policy {
                prefs.set_boolean(
                    sb_prefs::HASH_PREFIX_REAL_TIME_CHECKS_ALLOWED_BY_POLICY,
                    allowed,
                );
            }

            // Confirm result is correct and no histograms are logged.
            let histograms = Histograms::default();
            assert_eq!(
                determine_hash_real_time_selection(
                    test_case.is_off_the_record,
                    &prefs,
                    &features,
                    test_case.latest_country,
                    false,
                    test_case.are_background_lookups_allowed,
                    &histograms,
                ),
                test_case.expected_selection
            );
            check_no_usage_histograms(&histograms);

            // Confirm result is still correct and relevant histograms are logged.
            let histograms = Histograms::default();
            assert_eq!(
                determine_hash_real_time_selection(
                    test_case.is_off_the_record,
                    &prefs,
                    &features,
                    test_case.latest_country,
                    true,
                    test_case.are_background_lookups_allowed,
                    &histograms,
                ),
                test_case.expected_selection
            );
            if test_case.expected_log_usage_histograms {
                check_usage_histograms(&histograms, &test_case);
            } else {
                check_no_usage_histograms(&histograms);
            }

            assert_eq!(
                are_ohttp_key_fetches_enabled(
                    &prefs,
                    &features,
                    test_case.latest_country,
                    test_case.are_background_lookups_allowed,
                ),
                test_case.expected_ohttp_key_fetches_enabled
            );
        }
    }

    #[test]
    fn excluded_country_is_not_eligible() {
        assert!(!is_hash_real_time_lookup_eligible_in_location(Some("cn")));
        assert!(is_hash_real_time_lookup_eligible_in_location(Some("us")));
        assert!(is_hash_real_time_lookup_eligible_in_location(None));
    }

    #[test]
    fn branding_pretender_is_scoped() {
        assert!(!has_google_chrome_branding());
        {
            let _pretender = GoogleChromeBrandingPretenderForTesting::new();
            assert!(has_google_chrome_branding());
        }
        assert!(!has_google_chrome_branding());
    }

    #[test]
    fn configuring_prefs_are_the_selection_prefs() {
        let prefs = get_hash_real_time_selection_configuring_prefs();
        assert_eq!(
            prefs.profile_prefs,
            vec![
                "safebrowsing.enabled",
                "safebrowsing.enhanced",
                "safebrowsing.hash_prefix_real_time_checks_allowed_by_policy",
            ]
        );
        assert_eq!(prefs.local_state_prefs, vec![VARIATIONS_COUNTRY]);
    }
}
