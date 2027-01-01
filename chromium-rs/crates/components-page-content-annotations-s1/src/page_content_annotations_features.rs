// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_content_annotations/core/page_content_annotations_features.{h,cc}`,
//! for Linux and ChromeOS.
//!
//! Every function that reads a feature or its parameters takes the
//! [`FeatureList`] that the caller holds, in place of `base::FeatureList`'s
//! process-wide instance. The switches are read from the [`CommandLine`] that
//! the caller passes in.
//!
//! [`LanguageTag`] stands in for `base::i18n::LanguageTag`. Its language subtag
//! is lower-cased, and a tag only matches a supported locale by its language
//! subtag, which is what the supported lists of this file need.

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList, FeatureParam, ParamValue};
use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::time::TimeDelta;

use crate::page_content_annotations_switches as switches;

/// The stand-in for `base::i18n::LanguageTag`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageTag(String);

impl LanguageTag {
    /// `base::i18n::GetKnownLanguageTag()`, for a tag such as `en` or `en-US`.
    pub fn get_known_language_tag(tag: &str) -> Self {
        Self(tag.to_owned())
    }

    /// `LanguageTag::WithLanguageSubtagOnly()`: the tag without its region and
    /// script subtags, such as `en` for `en-AU`.
    pub fn with_language_subtag_only(&self) -> Self {
        let language = self
            .0
            .split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        Self(language)
    }
}

/// `IsSupportedLocale()`: the locale, or its language subtag, is in the list.
fn is_supported_locale(locale: &LanguageTag, supported_locales: &[LanguageTag]) -> bool {
    let language_only = locale.with_language_subtag_only();
    supported_locales.contains(locale) || supported_locales.contains(&language_only)
}

/// `IsSupportedCountry()`: `*` allows every country. A list that has no entries
/// allows every country too. Otherwise the list is compared without regard to
/// ASCII case.
fn is_supported_country(country_code: &str, supported_countries: &str) -> bool {
    if supported_countries == "*" {
        return true;
    }
    let supported: Vec<&str> = supported_countries
        .split(',')
        .map(trim_ascii_whitespace)
        .filter(|country| !country.is_empty())
        .collect();
    // An empty allowlist admits any country.
    if supported.is_empty() {
        return true;
    }
    supported
        .iter()
        .any(|supported_country| supported_country.eq_ignore_ascii_case(country_code))
}

/// `GetFieldTrialParamByFeatureAsInt()`: the parameter, or `default` when the
/// feature is off, the parameter is not set, or its value is not an integer.
fn param_as_int(features: &FeatureList, feature: &Feature, name: &str, default: i32) -> i32 {
    features
        .param(feature, name)
        .and_then(i32::parse_param)
        .unwrap_or(default)
}

/// `GetFieldTrialParamByFeatureAsDouble()`.
fn param_as_double(features: &FeatureList, feature: &Feature, name: &str, default: f64) -> f64 {
    features
        .param(feature, name)
        .and_then(f64::parse_param)
        .unwrap_or(default)
}

/// `kPageContentAnnotationsValidation`.
pub const PAGE_CONTENT_ANNOTATIONS_VALIDATION: Feature = Feature {
    name: "PageContentAnnotationsValidation",
    enabled_by_default: false,
};
/// `kOptimizationGuideUseContinueOnShutdownForPageContentAnnotations`. Enabled
/// on every platform except iOS.
pub const OPTIMIZATION_GUIDE_USE_CONTINUE_ON_SHUTDOWN_FOR_PAGE_CONTENT_ANNOTATIONS: Feature =
    Feature {
        name: "OptimizationGuideUseContinueOnShutdownForPageContentAnnotations",
        enabled_by_default: true,
    };
/// `kExtractRelatedSearchesFromPrefetchedZPSResponse`. Enabled on desktop only.
pub const EXTRACT_RELATED_SEARCHES_FROM_PREFETCHED_ZPS_RESPONSE: Feature = Feature {
    name: "ExtractRelatedSearchesFromPrefetchedZPSResponse",
    enabled_by_default: true,
};
/// `kAnnotatedPageContentExtraction`.
pub const ANNOTATED_PAGE_CONTENT_EXTRACTION: Feature = Feature {
    name: "AnnotatedPageContentExtraction",
    enabled_by_default: false,
};
/// `kAnnotatedPageContentExtractionOnHideFix`.
pub const ANNOTATED_PAGE_CONTENT_EXTRACTION_ON_HIDE_FIX: Feature = Feature {
    name: "AnnotatedPageContentExtractionOnHideFix",
    enabled_by_default: true,
};
/// `kPageContentExtractionAllowOnDemandWithoutObservers`.
pub const PAGE_CONTENT_EXTRACTION_ALLOW_ON_DEMAND_WITHOUT_OBSERVERS: Feature = Feature {
    name: "PageContentExtractionAllowOnDemandWithoutObservers",
    enabled_by_default: true,
};
/// `kAnnotatedPageContentNonSalientFiltering`.
pub const ANNOTATED_PAGE_CONTENT_NON_SALIENT_FILTERING: Feature = Feature {
    name: "AnnotatedPageContentNonSalientFiltering",
    enabled_by_default: true,
};
/// `kAnnotatedPageContentPDFTextExtraction`.
pub const ANNOTATED_PAGE_CONTENT_PDF_TEXT_EXTRACTION: Feature = Feature {
    name: "AnnotatedPageContentPDFTextExtraction",
    enabled_by_default: true,
};
/// `kPageContentExtractionCompressCache`.
pub const PAGE_CONTENT_EXTRACTION_COMPRESS_CACHE: Feature = Feature {
    name: "PageContentExtractionCompressCache",
    enabled_by_default: false,
};
/// `kOnDeviceCategoryClassifier`. Enabled on desktop only.
pub const ON_DEVICE_CATEGORY_CLASSIFIER: Feature = Feature {
    name: "OnDeviceCategoryClassifier",
    enabled_by_default: true,
};
/// `kOnDeviceTravelClassifier`.
pub const ON_DEVICE_TRAVEL_CLASSIFIER: Feature = Feature {
    name: "OnDeviceTravelClassifier",
    enabled_by_default: false,
};
/// `kPageContentCache`. Enabled on iOS only.
pub const PAGE_CONTENT_CACHE: Feature = Feature {
    name: "PageContentCache",
    enabled_by_default: false,
};
/// `kPageContentStoreLimitSqliteCacheSize`.
pub const PAGE_CONTENT_STORE_LIMIT_SQLITE_CACHE_SIZE: Feature = Feature {
    name: "PageContentStoreLimitSqliteCacheSize",
    enabled_by_default: false,
};
/// `kPageSettledMonitor`.
pub const PAGE_SETTLED_MONITOR: Feature = Feature {
    name: "PageSettledMonitor",
    enabled_by_default: true,
};
/// `kPageContentExtractionUsingPageSettledMonitor`.
pub const PAGE_CONTENT_EXTRACTION_USING_PAGE_SETTLED_MONITOR: Feature = Feature {
    name: "PageContentExtractionUsingPageSettledMonitor",
    enabled_by_default: true,
};
/// `kPageSettledMonitorExcludeAdFrameLoading`.
pub const PAGE_SETTLED_MONITOR_EXCLUDE_AD_FRAME_LOADING: Feature = Feature {
    name: "PageSettledMonitorExcludeAdFrameLoading",
    enabled_by_default: false,
};
/// `kPageSettledMonitorSkipAwaitVisualStateForHiddenTabs`.
pub const PAGE_SETTLED_MONITOR_SKIP_AWAIT_VISUAL_STATE_FOR_HIDDEN_TABS: Feature = Feature {
    name: "PageSettledMonitorSkipAwaitVisualStateForHiddenTabs",
    enabled_by_default: true,
};
/// `kPaintStabilityDeferInitialPaintTimeout`.
pub const PAINT_STABILITY_DEFER_INITIAL_PAINT_TIMEOUT: Feature = Feature {
    name: "PaintStabilityDeferInitialPaintTimeout",
    enabled_by_default: false,
};
/// `kPageStabilityExitStartDelayOnFirstPaint`.
pub const PAGE_STABILITY_EXIT_START_DELAY_ON_FIRST_PAINT: Feature = Feature {
    name: "PageStabilityExitStartDelayOnFirstPaint",
    enabled_by_default: false,
};

/// `kAnnotatedPageContentExcludeAdRelatedParam`.
pub const ANNOTATED_PAGE_CONTENT_EXCLUDE_AD_RELATED_PARAM: FeatureParam<bool> = FeatureParam {
    feature: &ANNOTATED_PAGE_CONTENT_NON_SALIENT_FILTERING,
    name: "exclude_ad_related",
    default: true,
};
/// `kPageContentCacheMaxCacheAgeInDays`.
pub const PAGE_CONTENT_CACHE_MAX_CACHE_AGE_IN_DAYS: FeatureParam<i32> = FeatureParam {
    feature: &PAGE_CONTENT_CACHE,
    name: "max_cache_age_in_days",
    default: 7,
};
/// `kPageContentCacheMaxTabs`.
pub const PAGE_CONTENT_CACHE_MAX_TABS: FeatureParam<i32> = FeatureParam {
    feature: &PAGE_CONTENT_CACHE,
    name: "max_cache_tabs_count",
    default: 50,
};
/// `kPageContentCacheEnableScreenshot`.
pub const PAGE_CONTENT_CACHE_ENABLE_SCREENSHOT: FeatureParam<bool> = FeatureParam {
    feature: &PAGE_CONTENT_CACHE,
    name: "enable_screenshot",
    default: false,
};
/// `kPageContentCacheUseUserEngagement`.
pub const PAGE_CONTENT_CACHE_USE_USER_ENGAGEMENT: FeatureParam<bool> = FeatureParam {
    feature: &PAGE_CONTENT_CACHE,
    name: "page_content_cache_use_user_engagement",
    default: false,
};
/// `kPageContentStoreSqliteCacheSizePages`.
pub const PAGE_CONTENT_STORE_SQLITE_CACHE_SIZE_PAGES: FeatureParam<i32> = FeatureParam {
    feature: &PAGE_CONTENT_STORE_LIMIT_SQLITE_CACHE_SIZE,
    name: "cache_size_pages",
    default: 16,
};
/// `kPageStabilityTimeout`.
pub const PAGE_STABILITY_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &PAGE_SETTLED_MONITOR,
    name: "page-stability-timeout",
    default: TimeDelta::from_secs(4),
};
/// `kPageStabilityMinWait`.
pub const PAGE_STABILITY_MIN_WAIT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &PAGE_SETTLED_MONITOR,
    name: "page-stability-min-wait",
    default: TimeDelta::from_secs(1),
};
/// `kPaintStabilityInitialPaintTimeout`.
pub const PAINT_STABILITY_INITIAL_PAINT_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &PAGE_SETTLED_MONITOR,
    name: "paint-stability-initial-paint-timeout",
    default: TimeDelta::from_secs(1),
};
/// `kPaintStabilitySubsequentPaintTimeout`.
pub const PAINT_STABILITY_SUBSEQUENT_PAINT_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &PAGE_SETTLED_MONITOR,
    name: "paint-stability-subsequent-paint-timeout",
    default: TimeDelta::from_secs(1),
};
/// `kObservationDelayTimeout`.
pub const OBSERVATION_DELAY_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &PAGE_SETTLED_MONITOR,
    name: "observation-delay-timeout",
    default: TimeDelta::from_secs(10),
};
/// `kObservationDelayLcp`.
pub const OBSERVATION_DELAY_LCP: FeatureParam<TimeDelta> = FeatureParam {
    feature: &PAGE_SETTLED_MONITOR,
    name: "observation-delay-lcp",
    default: TimeDelta::from_secs(1),
};

/// `kAnnotatedPageContentCaptureDelay` (file-local in the C++).
const ANNOTATED_PAGE_CONTENT_CAPTURE_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ANNOTATED_PAGE_CONTENT_EXTRACTION,
    name: "capture_delay",
    default: TimeDelta::from_secs(3),
};
/// `kAnnotatedPageContentStudyIncludeInnerText` (file-local in the C++).
const ANNOTATED_PAGE_CONTENT_STUDY_INCLUDE_INNER_TEXT: FeatureParam<bool> = FeatureParam {
    feature: &ANNOTATED_PAGE_CONTENT_EXTRACTION,
    name: "include_inner_text",
    default: false,
};
/// `kAnnotatedPageContentOnCriticalPath` (file-local in the C++).
const ANNOTATED_PAGE_CONTENT_ON_CRITICAL_PATH: FeatureParam<bool> = FeatureParam {
    feature: &ANNOTATED_PAGE_CONTENT_EXTRACTION,
    name: "on_critical_path",
    default: false,
};
/// `kAnnotatedPageContentMode` (file-local in the C++).
const ANNOTATED_PAGE_CONTENT_MODE: FeatureParam<&'static str> = FeatureParam {
    feature: &ANNOTATED_PAGE_CONTENT_EXTRACTION,
    name: "mode",
    default: "default",
};
/// `kPageContentExtractionTriggeringMode` (file-local in the C++).
const PAGE_CONTENT_EXTRACTION_TRIGGERING_MODE: FeatureParam<&'static str> = FeatureParam {
    feature: &ANNOTATED_PAGE_CONTENT_EXTRACTION,
    name: "triggering_mode",
    default: "on_load",
};
/// `kMaxPDFTextExtractionByteSizeParam` (file-local in the C++). 1 MB.
const MAX_PDF_TEXT_EXTRACTION_BYTE_SIZE_PARAM: FeatureParam<usize> = FeatureParam {
    feature: &ANNOTATED_PAGE_CONTENT_PDF_TEXT_EXTRACTION,
    name: "max_text_byte_size",
    default: 1_048_576,
};
/// `kPageSettledCaptureDelay` (file-local in the C++).
const PAGE_SETTLED_CAPTURE_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &PAGE_CONTENT_EXTRACTION_USING_PAGE_SETTLED_MONITOR,
    name: "capture_delay",
    default: TimeDelta::ZERO,
};

/// `kMinimumPageCategoryScoreToPersist`.
pub const MINIMUM_PAGE_CATEGORY_SCORE_TO_PERSIST: i32 = 85;

/// `PageContentExtractionTriggeringMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageContentExtractionTriggeringMode {
    OnLoad,
    OnHidden,
    OnLoadAndHidden,
}

/// `ShouldEnablePageContentAnnotations()`. Remote page metadata is always on.
pub fn should_enable_page_content_annotations() -> bool {
    true
}

/// `PCAServiceWaitForTitleDelayDuration()`.
pub fn pca_service_wait_for_title_delay_duration() -> TimeDelta {
    TimeDelta::from_millis(5000)
}

/// `MaxContentAnnotationRequestsCached()`.
pub fn max_content_annotation_requests_cached() -> usize {
    50
}

/// `ShouldExtractRelatedSearches()`.
pub fn should_extract_related_searches() -> bool {
    true
}

/// `ShouldExecutePageVisibilityModelOnPageContent()`. Off on 32-bit ARM
/// (`ARCH_CPU_ARMEL`), where the C++ returns false for every locale.
pub fn should_execute_page_visibility_model_on_page_content(locale: &LanguageTag) -> bool {
    if cfg!(target_arch = "arm") {
        return false;
    }
    let supported_locales: Vec<LanguageTag> = [
        "ar", "en", "es", "fa", "fr", "hi", "id", "pl", "pt", "tr", "vi",
    ]
    .iter()
    .map(|tag| LanguageTag::get_known_language_tag(tag))
    .collect();
    is_supported_locale(locale, &supported_locales)
}

/// `ShouldExecuteOnDeviceCategoryClassifierOnPageContent()`.
pub fn should_execute_on_device_category_classifier_on_page_content(
    features: &FeatureList,
    locale: &LanguageTag,
    country_code: &str,
) -> bool {
    // If the feature is overridden (e.g. via server-side config or command-line),
    // use that state.
    if features.is_overridden(&ON_DEVICE_CATEGORY_CLASSIFIER) {
        // Important: If a server-side config applies to this client (i.e. after
        // accounting for its filters), but the client gets assigned to the default
        // group, they will still take this code path and receive the state
        // specified via BASE_FEATURE() above.
        return features.is_enabled(&ON_DEVICE_CATEGORY_CLASSIFIER);
    }
    let supported_locales = [LanguageTag::get_known_language_tag("en")];
    features.is_enabled(&ON_DEVICE_CATEGORY_CLASSIFIER)
        && is_supported_locale(locale, &supported_locales)
        && is_supported_country_for_feature(
            features,
            country_code,
            &ON_DEVICE_CATEGORY_CLASSIFIER,
            "US",
        )
}

/// `NumBitsForRAPPORMetrics()`. At least 1.
pub fn num_bits_for_rappor_metrics(features: &FeatureList) -> i32 {
    // The number of bits must be at least 1.
    param_as_int(
        features,
        &PAGE_CONTENT_ANNOTATIONS_VALIDATION,
        "num_bits_for_rappor_metrics",
        4,
    )
    .max(1)
}

/// `NoiseProbabilityForRAPPORMetrics()`. Between 0 and 1.
pub fn noise_probability_for_rappor_metrics(features: &FeatureList) -> f64 {
    // The noise probability must be between 0 and 1.
    let probability = param_as_double(
        features,
        &PAGE_CONTENT_ANNOTATIONS_VALIDATION,
        "noise_prob_for_rappor_metrics",
        0.5,
    );
    // `std::max(0.0, std::min(1.0, p))`: `std::min` returns its first argument
    // when the second is NaN, so NaN gives 1.0.
    if probability.is_nan() {
        1.0
    } else {
        probability.clamp(0.0, 1.0)
    }
}

/// `AnnotateVisitBatchSize()`. Up to 5 URLs are shown on the tab resume module.
pub fn annotate_visit_batch_size() -> usize {
    5
}

/// `PageContentAnnotationValidationStartupDelay()`: the switch, else the
/// parameter `startup_delay` (in seconds, at least 1, default 30).
pub fn page_content_annotation_validation_startup_delay(
    features: &FeatureList,
    command_line: &CommandLine,
) -> TimeDelta {
    switches::page_content_annotations_validation_startup_delay(command_line).unwrap_or_else(|| {
        let seconds = param_as_int(
            features,
            &PAGE_CONTENT_ANNOTATIONS_VALIDATION,
            "startup_delay",
            30,
        )
        .max(1);
        TimeDelta::from_secs(i64::from(seconds))
    })
}

/// `PageContentAnnotationsValidationBatchSize()`: the switch, else the parameter
/// `batch_size` (at least 1, default 25).
pub fn page_content_annotations_validation_batch_size(
    features: &FeatureList,
    command_line: &CommandLine,
) -> usize {
    switches::page_content_annotations_validation_batch_size(command_line).unwrap_or_else(|| {
        let size = param_as_int(
            features,
            &PAGE_CONTENT_ANNOTATIONS_VALIDATION,
            "batch_size",
            25,
        )
        .max(1);
        // The C++ converts the int to `size_t`.
        size as usize
    })
}

/// `PageContentAnnotationBatchSizeTimeoutDuration()`.
pub fn page_content_annotation_batch_size_timeout_duration() -> TimeDelta {
    TimeDelta::from_secs(1)
}

/// `MaxVisitAnnotationCacheSize()`.
pub fn max_visit_annotation_cache_size() -> usize {
    50
}

/// `MaxRelatedSearchesCacheSize()`: the parameter `max_related_searches_cache_size`,
/// default 10. A negative value becomes a very large `size_t`, as in C++.
pub fn max_related_searches_cache_size(features: &FeatureList) -> usize {
    param_as_int(
        features,
        &EXTRACT_RELATED_SEARCHES_FROM_PREFETCHED_ZPS_RESPONSE,
        "max_related_searches_cache_size",
        10,
    ) as usize
}

/// `IsAnnotatedPageContentOnCriticalPath()`.
pub fn is_annotated_page_content_on_critical_path(features: &FeatureList) -> bool {
    ANNOTATED_PAGE_CONTENT_ON_CRITICAL_PATH.get(features)
}

/// `GetAnnotatedPageContentCaptureDelay()`.
pub fn get_annotated_page_content_capture_delay(features: &FeatureList) -> TimeDelta {
    ANNOTATED_PAGE_CONTENT_CAPTURE_DELAY.get(features)
}

/// `ShouldAnnotatedPageContentStudyIncludeInnerText()`.
pub fn should_annotated_page_content_study_include_inner_text(features: &FeatureList) -> bool {
    ANNOTATED_PAGE_CONTENT_STUDY_INCLUDE_INNER_TEXT.get(features)
}

/// `AnnotatedPageContentMode()`.
pub fn annotated_page_content_mode(features: &FeatureList) -> String {
    ANNOTATED_PAGE_CONTENT_MODE.get_string(features)
}

/// `MaxPDFTextExtractionByteSize()`. A parameter that does not fit in 32 bits
/// gives the default, truncated to 32 bits as in C++.
pub fn max_pdf_text_extraction_byte_size(features: &FeatureList) -> u32 {
    let limit = MAX_PDF_TEXT_EXTRACTION_BYTE_SIZE_PARAM.get(features);
    u32::try_from(limit).unwrap_or(MAX_PDF_TEXT_EXTRACTION_BYTE_SIZE_PARAM.default as u32)
}

/// `ShouldAnnotatedPageContentExcludeAdRelated()`.
pub fn should_annotated_page_content_exclude_ad_related(features: &FeatureList) -> bool {
    features.is_enabled(&ANNOTATED_PAGE_CONTENT_NON_SALIENT_FILTERING)
        && ANNOTATED_PAGE_CONTENT_EXCLUDE_AD_RELATED_PARAM.get(features)
}

/// `GetPageContentExtractionTriggeringMode()`. An unknown value means `on_load`.
pub fn get_page_content_extraction_triggering_mode(
    features: &FeatureList,
) -> PageContentExtractionTriggeringMode {
    match PAGE_CONTENT_EXTRACTION_TRIGGERING_MODE
        .get_string(features)
        .as_str()
    {
        "on_hidden" => PageContentExtractionTriggeringMode::OnHidden,
        "on_load_and_hidden" => PageContentExtractionTriggeringMode::OnLoadAndHidden,
        _ => PageContentExtractionTriggeringMode::OnLoad,
    }
}

/// `GetPageSettledCaptureDelay()`.
pub fn get_page_settled_capture_delay(features: &FeatureList) -> TimeDelta {
    PAGE_SETTLED_CAPTURE_DELAY.get(features)
}

/// `IsSupportedCountryForFeature()`. The feature's parameter `supported_countries`
/// is used when it is set, else `default_value`. Off features support no country.
pub fn is_supported_country_for_feature(
    features: &FeatureList,
    country_code: &str,
    feature: &Feature,
    default_value: &str,
) -> bool {
    if !features.is_enabled(feature) {
        return false;
    }
    let value = features
        .param(feature, "supported_countries")
        .filter(|value| !value.is_empty())
        .unwrap_or(default_value);
    is_supported_country(country_code, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_validation(params: &[(&str, &str)]) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&PAGE_CONTENT_ANNOTATIONS_VALIDATION, true);
        for (name, value) in params {
            features.set_param(&PAGE_CONTENT_ANNOTATIONS_VALIDATION, name, value);
        }
        features
    }

    #[test]
    fn invalid_page_content_rappor_metrics() {
        let features = with_validation(&[
            ("num_bits_for_rappor_metrics", "-1"),
            ("noise_prob_for_rappor_metrics", "-.5"),
        ]);
        assert_eq!(1, num_bits_for_rappor_metrics(&features));
        assert_eq!(0.0, noise_probability_for_rappor_metrics(&features));
    }

    #[test]
    fn valid_page_content_rappor_metrics() {
        let features = with_validation(&[
            ("num_bits_for_rappor_metrics", "2"),
            ("noise_prob_for_rappor_metrics", ".2"),
        ]);
        assert_eq!(2, num_bits_for_rappor_metrics(&features));
        assert_eq!(0.2, noise_probability_for_rappor_metrics(&features));
    }

    #[test]
    fn rappor_defaults_when_feature_is_off() {
        let features = FeatureList::default();
        assert_eq!(4, num_bits_for_rappor_metrics(&features));
        assert_eq!(0.5, noise_probability_for_rappor_metrics(&features));
    }

    #[test]
    fn rappor_probability_is_clamped_to_one() {
        let features = with_validation(&[("noise_prob_for_rappor_metrics", "3")]);
        assert_eq!(1.0, noise_probability_for_rappor_metrics(&features));
    }

    #[test]
    #[cfg(not(target_arch = "arm"))]
    fn visibility_model_locales() {
        // These are default enabled values.
        assert!(should_execute_page_visibility_model_on_page_content(
            &LanguageTag::get_known_language_tag("en")
        ));
        assert!(should_execute_page_visibility_model_on_page_content(
            &LanguageTag::get_known_language_tag("en-AU")
        ));
        assert!(should_execute_page_visibility_model_on_page_content(
            &LanguageTag::get_known_language_tag("en-CA")
        ));
        assert!(should_execute_page_visibility_model_on_page_content(
            &LanguageTag::get_known_language_tag("en-GB")
        ));
        assert!(should_execute_page_visibility_model_on_page_content(
            &LanguageTag::get_known_language_tag("en-US")
        ));
        assert!(should_execute_page_visibility_model_on_page_content(
            &LanguageTag::get_known_language_tag("fr")
        ));
        assert!(!should_execute_page_visibility_model_on_page_content(
            &LanguageTag::get_known_language_tag("zh-CN")
        ));
        assert!(!should_execute_page_visibility_model_on_page_content(
            &LanguageTag::get_known_language_tag("de")
        ));
        assert!(!should_execute_page_visibility_model_on_page_content(
            &LanguageTag::get_known_language_tag("und")
        ));
    }

    #[test]
    fn is_supported_country_for_feature_empty_params() {
        let mut features = FeatureList::default();
        // Empty params.
        features.set_enabled(&PAGE_CONTENT_ANNOTATIONS_VALIDATION, true);
        // Allow for both "" and "*" as `default_value`.
        assert!(is_supported_country_for_feature(
            &features,
            "US",
            &PAGE_CONTENT_ANNOTATIONS_VALIDATION,
            "",
        ));
        assert!(is_supported_country_for_feature(
            &features,
            "CA",
            &PAGE_CONTENT_ANNOTATIONS_VALIDATION,
            "*",
        ));
    }

    #[test]
    fn is_supported_country_for_feature_params_override() {
        // Specified params should override defaults.
        let features = with_validation(&[("supported_countries", "*")]);
        // All countries allowed by param, ignoring default_value allowlist.
        assert!(is_supported_country_for_feature(
            &features,
            "US",
            &PAGE_CONTENT_ANNOTATIONS_VALIDATION,
            "",
        ));
        assert!(is_supported_country_for_feature(
            &features,
            "CA",
            &PAGE_CONTENT_ANNOTATIONS_VALIDATION,
            "*",
        ));
        assert!(is_supported_country_for_feature(
            &features,
            "CA",
            &PAGE_CONTENT_ANNOTATIONS_VALIDATION,
            "US",
        ));
    }

    #[test]
    fn is_supported_country_uses_the_default_list_and_ignores_case() {
        let mut enabled = FeatureList::default();
        enabled.set_enabled(&ON_DEVICE_CATEGORY_CLASSIFIER, true);
        assert!(is_supported_country_for_feature(
            &enabled,
            "us",
            &ON_DEVICE_CATEGORY_CLASSIFIER,
            " US , CA ,",
        ));
        assert!(!is_supported_country_for_feature(
            &enabled,
            "DE",
            &ON_DEVICE_CATEGORY_CLASSIFIER,
            " US , CA ,",
        ));
        // A feature that is off supports no country.
        let mut off = FeatureList::default();
        off.set_enabled(&ON_DEVICE_CATEGORY_CLASSIFIER, false);
        assert!(!is_supported_country_for_feature(
            &off,
            "US",
            &ON_DEVICE_CATEGORY_CLASSIFIER,
            "*",
        ));
    }

    #[test]
    fn classifier_follows_the_override_before_the_default() {
        let features = FeatureList::default();
        let en = LanguageTag::get_known_language_tag("en");
        // Not overridden: on by default, with an English locale and a country in the default list.
        assert!(should_execute_on_device_category_classifier_on_page_content(&features, &en, "US"));
        assert!(
            !should_execute_on_device_category_classifier_on_page_content(
                &features,
                &LanguageTag::get_known_language_tag("fr"),
                "US"
            )
        );
        // Overridden to off: off, whatever the locale.
        let mut off = FeatureList::default();
        off.set_enabled(&ON_DEVICE_CATEGORY_CLASSIFIER, false);
        assert!(!should_execute_on_device_category_classifier_on_page_content(&off, &en, "US"));
    }

    #[test]
    fn durations_and_counts_with_params() {
        let features = FeatureList::default();
        let command_line = CommandLine::from_argv(["chrome"]);
        assert_eq!(
            TimeDelta::from_secs(30),
            page_content_annotation_validation_startup_delay(&features, &command_line)
        );
        assert_eq!(
            25,
            page_content_annotations_validation_batch_size(&features, &command_line)
        );

        let mut with_params = with_validation(&[("startup_delay", "0"), ("batch_size", "-4")]);
        with_params.set_enabled(&PAGE_CONTENT_ANNOTATIONS_VALIDATION, true);
        assert_eq!(
            TimeDelta::from_secs(1),
            page_content_annotation_validation_startup_delay(&with_params, &command_line)
        );
        assert_eq!(
            1,
            page_content_annotations_validation_batch_size(&with_params, &command_line)
        );

        let mut switched = CommandLine::from_argv(["chrome"]);
        switched.append_switch("page-content-annotations-validation-batch-size", "9");
        assert_eq!(
            9,
            page_content_annotations_validation_batch_size(&with_params, &switched)
        );
    }

    #[test]
    fn related_searches_cache_size_and_pdf_limit() {
        let features = FeatureList::default();
        assert_eq!(10, max_related_searches_cache_size(&features));
        assert_eq!(1_048_576, max_pdf_text_extraction_byte_size(&features));

        let mut tuned = FeatureList::default();
        tuned.set_enabled(&ANNOTATED_PAGE_CONTENT_PDF_TEXT_EXTRACTION, true);
        tuned.set_param(
            &ANNOTATED_PAGE_CONTENT_PDF_TEXT_EXTRACTION,
            "max_text_byte_size",
            "4096",
        );
        assert_eq!(4096, max_pdf_text_extraction_byte_size(&tuned));
        // Too large for 32 bits gives the default.
        tuned.set_param(
            &ANNOTATED_PAGE_CONTENT_PDF_TEXT_EXTRACTION,
            "max_text_byte_size",
            "4294967296",
        );
        assert_eq!(1_048_576, max_pdf_text_extraction_byte_size(&tuned));
    }

    #[test]
    fn triggering_mode_and_mode_strings() {
        let features = FeatureList::default();
        assert_eq!(
            PageContentExtractionTriggeringMode::OnLoad,
            get_page_content_extraction_triggering_mode(&features)
        );
        assert_eq!("default", annotated_page_content_mode(&features));

        let mut hidden = FeatureList::default();
        hidden.set_enabled(&ANNOTATED_PAGE_CONTENT_EXTRACTION, true);
        hidden.set_param(
            &ANNOTATED_PAGE_CONTENT_EXTRACTION,
            "triggering_mode",
            "on_hidden",
        );
        assert_eq!(
            PageContentExtractionTriggeringMode::OnHidden,
            get_page_content_extraction_triggering_mode(&hidden)
        );
        hidden.set_param(
            &ANNOTATED_PAGE_CONTENT_EXTRACTION,
            "triggering_mode",
            "bogus",
        );
        assert_eq!(
            PageContentExtractionTriggeringMode::OnLoad,
            get_page_content_extraction_triggering_mode(&hidden)
        );
    }

    #[test]
    fn ad_related_needs_both_the_feature_and_the_parameter() {
        let features = FeatureList::default();
        assert!(should_annotated_page_content_exclude_ad_related(&features));
        let mut off = FeatureList::default();
        off.set_enabled(&ANNOTATED_PAGE_CONTENT_NON_SALIENT_FILTERING, false);
        assert!(!should_annotated_page_content_exclude_ad_related(&off));
    }

    #[test]
    fn fixed_values() {
        assert!(should_enable_page_content_annotations());
        assert_eq!(50, max_content_annotation_requests_cached());
        assert!(should_extract_related_searches());
        assert_eq!(5, annotate_visit_batch_size());
        assert_eq!(50, max_visit_annotation_cache_size());
        assert_eq!(
            TimeDelta::from_millis(5000),
            pca_service_wait_for_title_delay_duration()
        );
        assert_eq!(
            TimeDelta::from_secs(1),
            page_content_annotation_batch_size_timeout_duration()
        );
        assert_eq!(85, MINIMUM_PAGE_CATEGORY_SCORE_TO_PERSIST);
    }
}
